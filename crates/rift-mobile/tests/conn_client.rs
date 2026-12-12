//! The connection lifecycle, ported 1:1 from the app's
//! `mobile-next/test/client.test.ts` (handshake, addresses, session, key
//! mismatch across paths, path status, closing). The pane subscription,
//! screens, outputs and input pacing stay in the app (its messages pass
//! through the core): their tests are not here; resuming is the byte
//! stream's (`after`, conn_stream.rs).

mod common;

use common::*;
use rift_mobile::conn::client::*;
use serde_json::json;

// --- handshake ---------------------------------------------------------------

#[test]
fn runs_noise_xx_sends_the_hello_in_message_3_then_open_on_welcome() {
    let mut t = setup(Setup::default());
    t.start();
    assert_eq!(t.last_gw().url, "ws://127.0.0.1:7878");
    assert_eq!(t.status(), "connecting");
    t.connect(0);
    assert_eq!(t.gw(0).frames.len(), 2, "message 1 and message 3");
    assert_eq!(t.gw(0).frames[0].len(), 32, "-> e, empty payload");
    assert_eq!(
        t.gw(0).client_hello,
        Some(json!({"v":2,"name":"Sam's iPhone","platform":"ios"}))
    );
    assert_eq!(status_str(t.state()), "connecting");
    t.recv(0, welcome());
    assert_eq!(js(t.state())["status"], "open");
    assert_eq!(js(t.state())["failure"], json!(null));
}

#[test]
fn aborts_on_a_gateway_key_that_is_not_the_pinned_one_no_message_3_no_retry() {
    let impostor = gateway_key().private;
    let mut t = setup(Setup {
        gateway_for: Some(Box::new(move |_| impostor)),
        ..Setup::default()
    });
    t.start();
    t.open(0);
    t.deliver(0);
    assert_eq!(
        t.gw(0).frames.len(),
        1,
        "only message 1: the hello was never sent"
    );
    assert!(!t.gw(0).handshake_done());
    assert!(t.gw(0).closed);
    assert_eq!(js(t.state())["status"], "failed");
    assert_eq!(js(t.state())["failure"], "key_mismatch");
    t.advance(60_000);
    assert_eq!(t.gws.len(), 1);
    // the impostor proved it holds its key
    assert_eq!(
        t.client.answered_by(),
        Some(rift_remote::transport::public_key(&impostor))
    );
}

#[test]
fn stops_on_a_gateway_hello_with_another_protocol_version() {
    let mut t = setup(Setup::default());
    t.start();
    t.gws[0].hello = json!({"v":3,"host":"h","os":"macos","version":"9"});
    t.open(0);
    t.deliver(0);
    assert_eq!(js(t.state())["status"], "failed");
    assert_eq!(js(t.state())["failure"], "version");
}

#[test]
fn an_auth_error_stops_reconnecting() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(
        0,
        json!({"t":"error","code":"auth","message":"this device is not paired"}),
    );
    let s = js(t.state());
    assert_eq!(s["status"], "failed");
    assert_eq!(s["failure"], "auth");
    assert_eq!(s["error"], "this device is not paired");
    assert_eq!(s["retryInMs"], json!(null));
    assert!(t.gw(0).closed);
    t.drop_sock(0);
    t.advance(60_000);
    assert_eq!(t.gws.len(), 1);
}

fn connected() -> T {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome());
    t
}

#[test]
fn closes_on_a_text_frame_and_on_a_forged_transport_frame() {
    let mut a = connected();
    a.text_frame(0);
    assert!(a.gw(0).closed);
    assert_eq!(a.status(), "closed");

    let mut b = connected();
    let mut forged = b.gws[0].encrypt(br#"{"t":"pong","n":1}"#, 65_000).remove(0);
    forged[3] ^= 1;
    b.raw(0, forged);
    assert!(b.gw(0).closed);
}

#[test]
fn gives_up_on_a_handshake_that_does_not_finish_in_time_and_tries_again() {
    let mut t = setup(Setup::default());
    t.start();
    t.open(0); // the gateway never answers message 1
    t.advance(HANDSHAKE_TIMEOUT_MS - 1);
    assert!(!t.gw(0).closed);
    t.advance(1);
    assert!(t.gw(0).closed);
    t.advance(backoff_delay(0, 0.5));
    assert_eq!(t.gws.len(), 2);
}

// --- addresses ---------------------------------------------------------------

#[test]
fn tries_the_addresses_in_order_then_prefers_the_one_that_worked() {
    let mut t = setup(Setup {
        addresses: vec!["192.168.1.29:7878".into(), "10.0.0.5:7878".into()],
        ..Setup::default()
    });
    t.start();
    assert_eq!(t.last_gw().url, "ws://192.168.1.29:7878");
    t.drop_sock(0); // unreachable
    assert_eq!(t.gws.len(), 2);
    assert_eq!(t.last_gw().url, "ws://10.0.0.5:7878");
    t.connect(1);
    t.recv(1, welcome());
    assert_eq!(t.client.preferred_address(), "10.0.0.5:7878");
    t.drop_sock(1);
    t.advance(backoff_delay(0, 0.5));
    assert_eq!(t.last_gw().url, "ws://10.0.0.5:7878");
}

#[test]
fn without_retry_fails_as_unreachable_after_one_pass() {
    let mut t = setup(Setup {
        addresses: vec!["192.168.1.29:7878".into(), "10.0.0.5:7878".into()],
        retry: false,
        ..Setup::default()
    });
    t.start();
    t.drop_sock(0);
    t.drop_sock(1);
    assert_eq!(js(t.state())["status"], "failed");
    assert_eq!(js(t.state())["failure"], "unreachable");
    t.advance(60_000);
    assert_eq!(t.gws.len(), 2);
}

// --- session -----------------------------------------------------------------

#[test]
fn pings_once_at_welcome_then_every_15_s_while_connected() {
    let mut t = connected();
    assert_eq!(t.gw(0).sent_t("ping"), vec![json!({"t":"ping","n":1})]);
    let before = t.gw(0).sent.len();
    for i in 2..=4 {
        t.advance(PING_INTERVAL_MS);
        t.recv(0, json!({"t":"pong","n":i}));
    }
    assert_eq!(
        t.gw(0).sent[before..],
        [
            json!({"t":"ping","n":2}),
            json!({"t":"ping","n":3}),
            json!({"t":"ping","n":4})
        ]
    );
}

#[test]
fn probes_every_second_while_asked_matching_pongs_that_come_back_out_of_order() {
    let mut t = connected();
    let pings = |t: &T| t.gw(0).sent_t("ping").len();
    assert_eq!(pings(&t), 1);
    t.call(|c, now, net| c.set_probing(now, net, true));
    assert_eq!(pings(&t), 2, "at once");
    t.advance(3 * PROBE_INTERVAL_MS);
    assert_eq!(pings(&t), 5);
    // a slow link: pongs of earlier pings arrive after later ones were sent
    t.recv(0, json!({"t":"pong","n":4}));
    assert_eq!(js(t.state())["paths"][0]["latencyMs"], 1000);
    t.recv(0, json!({"t":"pong","n":2}));
    assert_eq!(js(t.state())["paths"][0]["latencyMs"], 3000);
    t.call(|c, now, net| c.set_probing(now, net, false));
    let before = pings(&t);
    t.advance(PING_INTERVAL_MS - 1);
    assert_eq!(pings(&t), before);
    t.advance(1);
    assert_eq!(pings(&t), before + 1);
}

#[test]
fn measures_the_paths_round_trip_from_the_pong_of_its_ping() {
    let mut t = connected();
    assert_eq!(js(t.state())["paths"][0]["state"], "ok");
    assert_eq!(js(t.state())["paths"][0]["latencyMs"], json!(null));
    t.advance(84);
    t.recv(0, json!({"t":"pong","n":1}));
    assert_eq!(js(t.state())["paths"][0]["latencyMs"], 84);
    // a pong for a ping never sent changes nothing
    t.advance(500);
    t.recv(0, json!({"t":"pong","n":9}));
    assert_eq!(js(t.state())["paths"][0]["latencyMs"], 84);
}

#[test]
fn decodes_a_message_split_over_several_chunks_only_once_the_last_arrives() {
    let mut t = connected();
    let big = json!({"t":"output","id":"o1","pane":12,"block":1,"from":0,"text":"x".repeat(200_000),"total":1});
    t.recv(0, big);
    assert_eq!(t.msgs.last().unwrap()["t"], "output");
    let n = t.msgs.len();
    let frames = t.gws[0].encrypt(
        json!({"t":"done","pane":12,"block":87,"command":"cargo test","exit":0,"duration_ms":1})
            .to_string()
            .as_bytes(),
        7,
    );
    let (last, rest) = frames.split_last().unwrap();
    for f in rest {
        t.raw(0, f.clone());
    }
    assert_eq!(t.msgs.len(), n, "nothing before the last chunk");
    t.raw(0, last.clone());
    assert_eq!(t.msgs.last().unwrap()["t"], "done");
}

#[test]
fn reconnects_with_backoff_new_handshake_open_again_at_attempt_0() {
    let mut t = connected();
    t.drop_sock(0);
    assert_eq!(js(t.state())["status"], "closed");
    assert_eq!(js(t.state())["retryInMs"], backoff_delay(0, 0.5));
    t.advance(backoff_delay(0, 0.5));
    assert_eq!(t.gws.len(), 2);
    assert_eq!(js(t.state())["status"], "connecting");
    assert_eq!(js(t.state())["attempt"], 1);
    t.connect(1);
    assert!(t.gw(1).sent.is_empty(), "nothing before welcome");
    t.recv(1, welcome());
    assert_eq!(js(t.state())["status"], "open");
    assert_eq!(js(t.state())["attempt"], 0);
}

#[test]
fn reconnect_now_skips_the_wait() {
    let mut t = connected();
    t.drop_sock(0);
    assert_eq!(t.gws.len(), 1);
    t.call(|c, now, net| c.reconnect_now(now, net));
    assert_eq!(t.gws.len(), 2);
}

#[test]
fn backs_off_exponentially_from_half_a_second_to_a_10_s_cap_with_jitter() {
    assert_eq!(backoff_delay(0, 0.0), 250);
    assert_eq!(backoff_delay(0, 1.0), 500);
    assert_eq!(backoff_delay(1, 1.0), 1000);
    assert_eq!(backoff_delay(4, 1.0), 8000);
    assert_eq!(backoff_delay(5, 1.0), BACKOFF_CAP_MS);
    assert_eq!(backoff_delay(50, 1.0), BACKOFF_CAP_MS);
    assert_eq!(backoff_delay(50, 0.0), BACKOFF_CAP_MS / 2);

    let mut t = setup(Setup::default());
    t.start();
    let mut delays = Vec::new();
    for _ in 0..MAX_RETRIES {
        let i = t.last();
        t.drop_sock(i);
        let d = t.client.conn_state().retry_in_ms.unwrap();
        delays.push(d);
        t.advance(d);
    }
    assert_eq!(t.gws.len(), MAX_RETRIES as usize + 1);
    assert_eq!(delays, [375, 750, 1500, 3000, 6000]);
}

fn give_up_by_retries(t: &mut T) {
    for _ in 0..MAX_RETRIES {
        let i = t.last();
        t.drop_sock(i);
        let d = t.client.conn_state().retry_in_ms.unwrap();
        t.advance(d);
    }
    let i = t.last();
    t.drop_sock(i);
}

#[test]
fn a_probe_after_giving_up_tries_one_round_no_answer_stops_it_again() {
    let mut t = setup(Setup::default());
    t.start();
    give_up_by_retries(&mut t);
    assert_eq!(js(t.state())["failure"], "gave_up");
    let before = t.gws.len();
    let heard = t.states.len();
    t.call(|c, now, net| c.probe(now, net));
    assert_eq!(t.gws.len(), before + 1);
    // the card keeps saying it stopped while the probe is out
    assert_eq!(t.states.len(), heard);
    let i = t.last();
    t.drop_sock(i);
    let s = js(t.state());
    assert_eq!(
        (s["status"].clone(), s["failure"].clone()),
        (json!("failed"), json!("gave_up"))
    );
    assert_eq!(s["retryInMs"], json!(null));
    t.advance(60_000);
    assert_eq!(t.gws.len(), before + 1);

    // an answer connects
    t.call(|c, now, net| c.probe(now, net));
    let i = t.last();
    t.connect(i);
    t.recv(i, welcome());
    assert_eq!(js(t.state())["status"], "open");
}

#[test]
fn a_probe_leaves_a_client_alone_unless_it_gave_up() {
    let mut t = setup(Setup::default());
    t.start();
    let before = t.gws.len();
    t.call(|c, now, net| c.probe(now, net));
    assert_eq!(t.gws.len(), before);
}

#[test]
fn stops_after_max_retries_failed_retries_and_starts_again_at_once_on_a_restart() {
    let mut t = setup(Setup::default());
    t.start();
    give_up_by_retries(&mut t);
    let s = js(t.client.conn_state());
    assert_eq!(s["status"], "failed");
    assert_eq!(s["failure"], "gave_up");
    assert_eq!(s["retryInMs"], json!(null));
    assert_eq!(s["attempt"], MAX_RETRIES);
    let used = t.gws.len();
    t.advance(120_000);
    assert_eq!(t.gws.len(), used);
    // the phone is back online, or the user taps Try again
    t.call(|c, now, net| c.restart(now, net, false));
    let s = js(t.client.conn_state());
    assert_eq!(s["status"], "connecting");
    assert_eq!(s["failure"], json!(null));
    assert_eq!(s["attempt"], 0);
    assert_eq!(t.gws.len(), used + 1);
}

#[test]
fn give_up_ends_the_retrying_at_once_and_is_a_no_op_once_open() {
    let mut t = setup(Setup::default());
    t.start();
    t.drop_sock(0);
    assert_eq!(t.status(), "closed");
    t.call(|c, now, net| c.give_up(now, net));
    let s = js(t.client.conn_state());
    assert_eq!(s["status"], "failed");
    assert_eq!(s["failure"], "gave_up");
    assert_eq!(s["retryInMs"], json!(null));
    assert_eq!(s["retryAt"], json!(null));
    assert_eq!(s["attempt"], 0);
    let used = t.gws.len();
    t.advance(120_000);
    assert_eq!(t.gws.len(), used);
    let mut open = connected();
    open.call(|c, now, net| c.give_up(now, net));
    assert_eq!(open.status(), "open");
}

#[test]
fn a_non_auth_error_keeps_the_connection() {
    let mut t = connected();
    t.recv(
        0,
        json!({"t":"error","code":"no_pane","message":"pane 12 closed"}),
    );
    assert_eq!(t.status(), "open");
    assert_eq!(js(t.client.conn_state())["error"], "pane 12 closed");
    assert_eq!(t.msgs.last().unwrap()["t"], "error", "passed up to the app");
}

#[test]
fn reconnects_when_the_gateway_goes_silent_for_45_s() {
    let mut t = connected();
    t.advance(IDLE_TIMEOUT_MS - 1);
    assert_eq!(t.gws.len(), 1);
    assert!(!t.gw(0).closed);
    t.advance(1);
    assert!(t.gw(0).closed);
    t.advance(backoff_delay(0, 0.5));
    assert_eq!(t.gws.len(), 2);
}

#[test]
fn stop_closes_the_socket_and_never_reconnects() {
    let mut t = connected();
    t.call(|c, now, net| c.stop(now, net));
    assert!(t.gw(0).closed);
    assert_eq!(status_str(t.state()), "closed");
    t.advance(60_000);
    assert_eq!(t.gws.len(), 1);
}

#[test]
fn passes_unknown_messages_up_and_ignores_malformed_ones() {
    let mut t = connected();
    let n = t.msgs.len();
    t.recv(0, json!({"t":"telemetry","x":1}));
    t.recv(0, json!([1, 2]));
    t.recv(0, json!({"x":1}));
    assert_eq!(t.msgs.len(), n + 1, "the app decides on types it knows");
    let mut bad = t.gws[0].encrypt(b"\x00not json", 65_000);
    let f = bad.remove(0);
    // (encrypt adds its own flag: this plaintext is "\0\0not json")
    t.raw(0, f);
    assert_eq!(t.msgs.len(), n + 1);
    assert_eq!(t.status(), "open");
}

#[test]
fn the_apps_messages_go_out_with_their_ids_and_answers_come_back() {
    let mut t = connected();
    assert!(t.send(r#"{"t":"run","id":"r1","pane":12,"command":"cargo fmt --all"}"#));
    assert!(t.send(r#"{"t":"keys","id":"k2","pane":12,"keys":["ctrl+c"]}"#));
    assert!(t.send(r#"{"t":"forget"}"#));
    let sent = &t.gw(0).sent;
    assert_eq!(
        sent[sent.len() - 3..],
        [
            json!({"t":"run","id":"r1","pane":12,"command":"cargo fmt --all"}),
            json!({"t":"keys","id":"k2","pane":12,"keys":["ctrl+c"]}),
            json!({"t":"forget"})
        ]
    );
    t.recv(0, json!({"t":"ack","id":"r1","ok":false,"error":"forbidden","message":"this device may only view"}));
    t.recv(0, json!({"t":"done","pane":12,"block":87,"command":"cargo test","exit":0,"duration_ms":260500}));
    let n = t.msgs.len();
    assert_eq!(t.msgs[n - 2]["t"], "ack");
    assert_eq!(t.msgs[n - 1]["t"], "done");
}

#[test]
fn refuses_messages_while_not_connected_over_4_kib_and_the_ones_the_core_owns() {
    let mut t = setup(Setup::default());
    assert!(!t.send(r#"{"t":"run","id":"r1","pane":12,"command":"ls"}"#));
    let mut c = connected();
    let keys = json!({"t":"keys","id":"k1","pane":12,"keys":vec!["up"; 20]}).to_string();
    assert!(c.send(&keys));
    // 2048 quotes are a valid command but escape to 4096 bytes of JSON: over 4 KiB
    let run = json!({"t":"run","id":"r1","pane":12,"command":"\"".repeat(2048)}).to_string();
    assert!(!c.send(&run));
    assert!(c.gw(0).sent_t("run").is_empty());
    // a paste may pass the usual limit, as an upload chunk does
    let paste = json!({"t":"paste","id":"p1","pane":12,"text":"x".repeat(10_000)}).to_string();
    assert!(c.send(&paste));
    // the stream and the pings are the core's
    assert!(!c.send(r#"{"t":"stream","pane":12,"after":null}"#));
    assert!(!c.send(r#"{"t":"ping","n":99}"#));
    assert!(!c.send(r#"{"t":"no_such"}"#));
}

#[test]
fn an_image_going_out_keeps_the_connection_alive_past_the_silence_timeout_until_its_ack() {
    let mut t = connected();
    let chunk =
        json!({"t":"upload","id":"u1","pane":12,"size":3,"offset":0,"data":"AAAA"}).to_string();
    assert!(t.send(&chunk));
    t.advance(IDLE_TIMEOUT_MS + 5_000);
    assert!(!t.gw(0).closed, "the pong waits behind the chunks");
    t.recv(0, json!({"t":"ack","id":"u1","ok":true}));
    t.advance(IDLE_TIMEOUT_MS);
    assert!(t.gw(0).closed);
}

#[test]
fn an_image_never_keeps_a_dead_connection_past_the_uploads_own_limit() {
    let mut t = connected();
    let chunk =
        json!({"t":"upload","id":"u1","pane":12,"size":3,"offset":0,"data":"AAAA"}).to_string();
    assert!(t.send(&chunk));
    t.advance(UPLOAD_LIVE_MS - 1);
    assert!(!t.gw(0).closed);
    t.advance(1);
    assert!(t.gw(0).closed);
}

// --- key mismatch across paths -------------------------------------------------

const RELAY: &str = "wss://relay.example.com";

/// Answers message 1 with the gateway's message 2, where the pinned key is
/// checked.
fn answer(t: &mut T, i: usize) {
    t.open(i);
    t.deliver(i);
}

#[test]
fn a_lan_address_with_another_key_is_skipped_never_sent_the_hello_and_the_relay_connects() {
    let lan = gateway_key().private;
    let mut t = setup(Setup {
        addresses: vec!["192.168.1.29:7878".into()],
        relay: Some(RELAY.into()),
        ..Setup::default()
    });
    let paired = t.gateway.private;
    t = with_gateways(t, move |url| {
        if url.starts_with("ws://") {
            lan
        } else {
            paired
        }
    });
    t.start();
    answer(&mut t, 0);
    assert!(t.gw(0).client_hello.is_none());
    assert!(t.gw(0).closed);
    assert!(
        t.last_gw()
            .url
            .starts_with("wss://relay.example.com/connect?id=")
    );
    assert!(!t.states.iter().any(|s| status_str(s) == "failed"));
    t.connect(1);
    t.recv(1, welcome());
    let s = js(t.state());
    assert_eq!(s["status"], "open");
    assert_eq!(s["path"]["kind"], "relay");
}

/// The same client with the gateways behind its URLs chosen by `f`.
fn with_gateways(mut t: T, f: impl Fn(&str) -> [u8; 32] + 'static) -> T {
    t.set_gateway_for(Box::new(f));
    t
}

#[test]
fn the_relay_answering_with_another_key_fails_for_good() {
    let relay_impostor = gateway_key().private;
    let mut t = setup(Setup {
        addresses: vec!["192.168.1.29:7878".into()],
        relay: Some(RELAY.into()),
        ..Setup::default()
    });
    let paired = t.gateway.private;
    t = with_gateways(t, move |url| {
        if url.starts_with("wss://") {
            relay_impostor
        } else {
            paired
        }
    });
    t.start();
    t.drop_sock(0); // the LAN address does not answer
    answer(&mut t, 1);
    assert!(t.gw(1).client_hello.is_none());
    assert_eq!(js(t.state())["failure"], "key_mismatch");
    t.advance(60_000);
    assert_eq!(t.gws.len(), 2);
}

#[test]
fn without_a_relay_fails_only_when_every_address_answered_with_another_key() {
    let lan = gateway_key().private;
    let mut t = setup(Setup {
        addresses: vec!["192.168.1.29:7878".into(), "10.0.0.5:7878".into()],
        ..Setup::default()
    });
    t = with_gateways(t, move |_| lan);
    t.start();
    answer(&mut t, 0);
    assert_eq!(status_str(t.state()), "connecting");
    answer(&mut t, 1);
    assert_eq!(js(t.state())["failure"], "key_mismatch");
    assert!(t.gws.iter().all(|g| g.client_hello.is_none()));

    // One address with another key, one that does not answer: keep trying.
    let mut m = setup(Setup {
        addresses: vec!["192.168.1.29:7878".into(), "10.0.0.5:7878".into()],
        ..Setup::default()
    });
    let paired = m.gateway.private;
    m = with_gateways(
        m,
        move |url| if url.contains("192.168") { lan } else { paired },
    );
    m.start();
    answer(&mut m, 0);
    m.drop_sock(1);
    let s = js(m.state());
    assert_eq!(s["status"], "closed");
    assert_eq!(s["failure"], json!(null));
    assert_ne!(s["retryInMs"], json!(null));
}

#[test]
fn a_network_change_restart_tries_a_key_mismatch_again_but_not_an_auth_failure() {
    let lan = gateway_key().private;
    let mut a = setup(Setup::default());
    a = with_gateways(a, move |_| lan);
    a.start();
    answer(&mut a, 0);
    assert_eq!(js(a.state())["failure"], "key_mismatch");
    a.call(|c, now, net| c.restart(now, net, true));
    assert_eq!(a.gws.len(), 2);
    assert_eq!(status_str(a.state()), "connecting");
    assert_eq!(js(a.state())["failure"], json!(null));

    let mut b = setup(Setup::default());
    b.start();
    b.connect(0);
    b.recv(
        0,
        json!({"t":"error","code":"auth","message":"this device is not paired"}),
    );
    b.call(|c, now, net| c.restart(now, net, true));
    assert_eq!(b.gws.len(), 1);
    assert_eq!(js(b.state())["failure"], "auth");
}

// --- path status (the Connection sheet) ----------------------------------------

const LAN: &str = "192.168.1.29:7878";

fn lan_and_relay() -> T {
    setup(Setup {
        addresses: vec![LAN.into()],
        relay: Some(RELAY.into()),
        ..Setup::default()
    })
}

fn path_states(s: &ConnState) -> Vec<String> {
    js(s)["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["state"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn lists_every_path_in_trying_order_idle_before_anything_is_tried() {
    let t = lan_and_relay();
    let s = js(t.client.conn_state());
    assert_eq!(s["paths"][0]["path"]["kind"], "lan");
    assert_eq!(s["paths"][1]["path"]["kind"], "relay");
    assert_eq!(path_states(t.client.conn_state()), ["idle", "idle"]);
}

#[test]
fn a_lan_address_that_does_not_answer_fails_with_how_long_it_waited_and_the_relay_is_tried() {
    let mut t = lan_and_relay();
    t.start();
    assert_eq!(path_states(t.state()), ["trying", "idle"]);
    t.open(0); // answers the socket, never the handshake
    t.advance(1_500);
    let s = js(t.state());
    assert_eq!(s["paths"][0]["state"], "failed");
    assert_eq!(s["paths"][0]["error"], "no answer from the computer");
    assert_eq!(s["paths"][0]["waitedMs"], 1_500);
    assert_eq!(s["paths"][0]["reached"], true);
    assert_eq!(s["paths"][1]["state"], "trying");
    assert_eq!(s["paths"][1]["reached"], false);
    assert_eq!(s["path"]["kind"], "relay");
    assert_ne!(s["since"], json!(null));
}

#[test]
fn keeps_the_relays_close_reason_and_a_sockets_error_message_as_the_paths_error() {
    let mut t = lan_and_relay();
    t.start();
    t.error(0, Some("connect ECONNREFUSED"));
    t.drop_sock(0);
    let s = js(t.state());
    assert_eq!(s["paths"][0]["state"], "failed");
    assert_eq!(s["paths"][0]["error"], "connect ECONNREFUSED");
    // the relay opens, then closes the pair with its reason
    t.open(1);
    t.close(1, Some("the gateway did not answer"));
    let s = js(t.state());
    assert_eq!(s["paths"][1]["state"], "failed");
    assert_eq!(s["paths"][1]["error"], "the gateway did not answer");
    assert_eq!(s["paths"][1]["reached"], true);
}

#[test]
fn a_failed_relay_upgrade_reports_a_bare_error_then_the_close_reason_that_names_the_404() {
    let mut t = lan_and_relay();
    t.start();
    t.drop_sock(0);
    t.error(1, None);
    t.close(1, Some("Received bad response code from server: 404."));
    assert_eq!(
        js(t.state())["paths"][1]["error"],
        "Received bad response code from server: 404."
    );
}

#[test]
fn a_round_that_ends_schedules_a_retry_with_its_time_and_the_next_round_starts_every_path_over() {
    let mut t = lan_and_relay();
    t.start();
    t.drop_sock(0);
    t.drop_sock(1);
    let s = t.state().clone();
    assert_eq!(status_str(&s), "closed");
    assert_eq!(path_states(&s), ["failed", "failed"]);
    assert_eq!(s.retry_at, Some(t.now + s.retry_in_ms.unwrap()));
    t.advance(s.retry_in_ms.unwrap());
    let next = t.state().clone();
    assert_eq!(status_str(&next), "connecting");
    assert_eq!(next.retry_at, None);
    assert_eq!(path_states(&next), ["trying", "idle"]);
}

#[test]
fn welcome_marks_the_working_path_ok_and_clears_the_others_and_the_wait() {
    let mut t = lan_and_relay();
    t.start();
    t.drop_sock(0);
    t.connect(1);
    t.recv(1, welcome());
    let s = t.state();
    assert_eq!(path_states(s), ["idle", "ok"]);
    assert_eq!((status_str(s), s.since, s.retry_at), ("open", None, None));
}

#[test]
fn a_connection_that_breaks_marks_its_path_failed_with_the_reason_and_starts_the_wait() {
    let mut t = connected();
    t.advance(IDLE_TIMEOUT_MS);
    let s = t
        .states
        .iter()
        .find(|s| status_str(s) == "closed")
        .unwrap()
        .clone();
    assert_eq!(js(&s)["paths"][0]["state"], "failed");
    assert_eq!(js(&s)["paths"][0]["error"], "gateway stopped responding");
    assert!(s.since.is_some());
}

#[test]
fn suspending_leaves_no_path_trying() {
    let mut t = lan_and_relay();
    t.start();
    t.call(|c, now, net| c.suspend(now, net, ConnStatus::Offline));
    let s = t.state();
    assert_eq!(
        (status_str(s), s.since, s.retry_at),
        ("offline", None, None)
    );
    assert_eq!(path_states(s), ["idle", "idle"]);
}

#[test]
fn a_key_mismatch_fails_the_relay_path_with_the_error() {
    let mut t = lan_and_relay();
    let paired = t.gateway.private;
    let other = gateway_key().private;
    t = with_gateways(t, move |url| {
        if url.starts_with("wss://") {
            other
        } else {
            paired
        }
    });
    t.start();
    t.drop_sock(0);
    t.open(1);
    t.deliver(1);
    let s = js(t.state());
    assert_eq!(s["status"], "failed");
    assert_eq!(s["failure"], "key_mismatch");
    assert_eq!(s["paths"][1]["state"], "failed");
    assert_eq!(s["paths"][1]["error"], KEY_MISMATCH);
}

// --- closing (the computer said it stops) ----------------------------------------

#[test]
fn remembers_the_closing_until_the_next_welcome() {
    let mut t = connected();
    let at = t.now;
    t.recv(0, json!({"t":"closing","reason":"update","back_in_s":60}));
    let s = js(t.client.conn_state());
    assert_eq!(s["status"], "open");
    assert_eq!(
        s["closing"],
        json!({"reason":"update","backInS":60,"at":at})
    );
    t.drop_sock(0);
    t.advance(UPDATE_RETRY_MS);
    t.connect(1);
    t.recv(1, welcome());
    let s = js(t.client.conn_state());
    assert_eq!(
        (
            s["status"].clone(),
            s["attempt"].clone(),
            s["closing"].clone()
        ),
        (json!("open"), json!(0), json!(null))
    );
}

#[test]
fn an_update_reconnects_every_3_s_for_the_grace_without_counting_retries_then_backs_off_as_usual() {
    let mut t = connected();
    t.recv(0, json!({"t":"closing","reason":"update","back_in_s":60}));
    let at = t.now;
    t.drop_sock(0);
    let mut rounds = 0;
    while t.client.conn_state().closing.is_some() {
        let s = t.client.conn_state().clone();
        assert_eq!(status_str(&s), "closed");
        assert_eq!(
            (s.attempt, s.retry_in_ms, s.failure),
            (0, Some(UPDATE_RETRY_MS), None)
        );
        assert_eq!(s.retry_at, Some(t.now + UPDATE_RETRY_MS));
        t.advance(UPDATE_RETRY_MS);
        assert_eq!(t.status(), "connecting");
        let i = t.last();
        t.drop_sock(i); // Rift is not back yet
        rounds += 1;
    }
    // every round of the grace was tried, far more than MAX_RETRIES, none counted
    assert!(t.now - at >= UPDATE_GRACE_MS);
    assert_eq!(rounds, UPDATE_GRACE_MS / UPDATE_RETRY_MS);
    assert_eq!(t.gws.len() as u64, rounds + 1);
    // after it: the usual backoff and the usual MAX_RETRIES from attempt 0
    let s = t.client.conn_state().clone();
    assert_eq!(
        (status_str(&s), s.attempt, s.retry_in_ms),
        ("closed", 0, Some(375))
    );
    let mut delays = Vec::new();
    for _ in 0..MAX_RETRIES {
        let d = t.client.conn_state().retry_in_ms.unwrap();
        delays.push(d);
        t.advance(d);
        let i = t.last();
        t.drop_sock(i);
    }
    assert_eq!(delays, [375, 750, 1500, 3000, 6000]);
    let s = js(t.client.conn_state());
    assert_eq!(s["failure"], "gave_up");
    assert_eq!(s["attempt"], MAX_RETRIES);
    assert_eq!(s["closing"], json!(null));
}

#[test]
fn cancel_during_an_updates_wait_stops_it_as_gave_up_try_again_resumes_the_wait() {
    let mut t = connected();
    t.recv(0, json!({"t":"closing","reason":"update","back_in_s":60}));
    t.drop_sock(0);
    t.call(|c, now, net| c.restart(now, net, false)); // Try again: at once, still the update's cadence
    assert_eq!(t.gws.len(), 2);
    t.drop_sock(1);
    let s = t.client.conn_state().clone();
    assert_eq!(
        (status_str(&s), s.attempt, s.retry_in_ms),
        ("closed", 0, Some(UPDATE_RETRY_MS))
    );
    t.call(|c, now, net| c.give_up(now, net));
    let s = js(t.client.conn_state());
    assert_eq!(s["failure"], "gave_up");
    assert_eq!(s["closing"], json!(null));
    t.advance(60_000);
    assert_eq!(t.gws.len(), 2);
}

#[test]
fn a_probe_of_a_quit_computer_that_finds_nothing_still_says_rift_quit() {
    let mut t = connected();
    t.recv(0, json!({"t":"closing","reason":"quit"}));
    t.drop_sock(0);
    assert_eq!(js(t.client.conn_state())["failure"], "host_quit");
    // the app's quiet round every 30 s while it is open: nothing answers
    let before = t.gws.len();
    t.call(|c, now, net| c.probe(now, net));
    assert_eq!(t.gws.len(), before + 1);
    let i = t.last();
    t.drop_sock(i);
    let s = js(t.client.conn_state());
    assert_eq!(
        (s["status"].clone(), s["failure"].clone()),
        (json!("failed"), json!("host_quit"))
    );
    // Rift opened again: the next probe connects
    t.call(|c, now, net| c.probe(now, net));
    let i = t.last();
    t.connect(i);
    t.recv(i, welcome());
    assert_eq!(js(t.state())["status"], "open");
}

#[test]
fn remote_access_turned_off_ends_as_remote_off_never_as_a_quit() {
    let mut t = connected();
    t.recv(0, json!({"t":"closing","reason":"remote_off"}));
    assert_eq!(js(t.client.conn_state())["closing"]["reason"], "remote_off");
    t.drop_sock(0);
    let s = js(t.client.conn_state());
    assert_eq!(
        (
            s["status"].clone(),
            s["failure"].clone(),
            s["retryInMs"].clone()
        ),
        (json!("failed"), json!("remote_off"), json!(null))
    );
    // the app's quiet round finds nothing: still off, not "Rift quit" or "gave up"
    t.call(|c, now, net| c.probe(now, net));
    let i = t.last();
    t.drop_sock(i);
    assert_eq!(js(t.client.conn_state())["failure"], "remote_off");
    // turned on again: Try again connects
    t.call(|c, now, net| c.restart(now, net, false));
    let i = t.last();
    t.connect(i);
    t.recv(i, welcome());
    assert_eq!(js(t.state())["status"], "open");
}

#[test]
fn a_quit_ends_as_host_quit_without_retrying_try_again_starts_over() {
    let mut t = connected();
    t.recv(0, json!({"t":"closing","reason":"quit"}));
    let s = js(t.client.conn_state());
    assert_eq!(s["status"], "open");
    assert_eq!(s["closing"]["reason"], "quit");
    assert_eq!(s["closing"]["backInS"], json!(null));
    t.drop_sock(0);
    let s = js(t.client.conn_state());
    assert_eq!(s["failure"], "host_quit");
    assert_eq!(
        (
            s["retryInMs"].clone(),
            s["retryAt"].clone(),
            s["closing"].clone()
        ),
        (json!(null), json!(null), json!(null))
    );
    t.advance(120_000);
    assert_eq!(t.gws.len(), 1);
    // the user taps Try again, the phone is back online, or the app opens
    t.call(|c, now, net| c.restart(now, net, false));
    let s = js(t.client.conn_state());
    assert_eq!(
        (
            s["status"].clone(),
            s["failure"].clone(),
            s["attempt"].clone()
        ),
        (json!("connecting"), json!(null), json!(0))
    );
    assert_eq!(t.gws.len(), 2);
    // still not there: the usual backoff
    t.drop_sock(1);
    let s = t.client.conn_state().clone();
    assert_eq!(
        (status_str(&s), s.attempt, s.retry_in_ms),
        ("closed", 0, Some(375))
    );
}

#[test]
fn ignores_an_unknown_message_type_and_a_malformed_closing() {
    let mut t = connected();
    t.recv(0, json!({"t":"closing_soon","reason":"quit"}));
    t.recv(0, json!({"t":"closing","reason":"crash"}));
    t.recv(0, json!({"t":"closing","reason":"update","back_in_s":-5}));
    let s = js(t.client.conn_state());
    assert_eq!(
        (s["status"].clone(), s["closing"].clone()),
        (json!("open"), json!(null))
    );
    t.drop_sock(0);
    let s = t.client.conn_state().clone();
    assert_eq!(
        (status_str(&s), s.attempt, s.retry_in_ms, s.failure),
        ("closed", 0, Some(375), None)
    );
}

// --- the wire's own fixtures -------------------------------------------------------

#[test]
fn the_gateways_fixture_welcome_and_closing_are_understood() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../rift-remote/fixtures/server/"
    );
    let read = |f: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}{f}")).unwrap()).unwrap()
    };
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, read("welcome-addresses.json"));
    assert_eq!(t.status(), "open");
    assert_eq!(
        t.client.lan_addresses(),
        ["172.16.10.63:7878", "192.168.0.149:7878", "127.0.0.1:7878"]
    );
    t.recv(0, read("closing-update.json"));
    assert!(t.client.conn_state().closing.is_some());
    t.recv(0, read("closing-remote-off.json"));
    assert_eq!(js(t.client.conn_state())["closing"]["reason"], "remote_off");
}
