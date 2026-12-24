//! The LAN addresses and the relay tried together: the LAN has a head start
//! of 250 ms, and the first LAN socket that opens takes over.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use rift_mobile::Pane;
use rift_mobile::conn::client::*;
use rift_remote::protocol::StreamKind;
use serde_json::json;

const RELAY: &str = "wss://relay.example.com";
const A: &str = "192.168.1.29:7878";
const B: &str = "10.0.0.5:7878";

fn race(addresses: &[&str]) -> T {
    setup(Setup {
        addresses: addresses.iter().map(|a| a.to_string()).collect(),
        relay: Some(RELAY.into()),
        ..Setup::default()
    })
}

/// The LAN addresses answer with another key, the relay with the paired one.
fn lan_impostor(mut t: T) -> T {
    let (lan, paired) = (gateway_key().private, t.gateway.private);
    t.set_gateway_for(Box::new(move |url| {
        if url.starts_with("ws://") {
            lan
        } else {
            paired
        }
    }));
    t
}

fn path_states(t: &T) -> Vec<String> {
    js(t.client.conn_state())["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["state"].as_str().unwrap().to_string())
        .collect()
}

fn path_kind(t: &T) -> String {
    let s = js(t.client.conn_state());
    s["path"]["kind"].as_str().unwrap().to_string()
}

#[test]
fn addresses_that_never_answer_hold_the_relay_back_for_250_ms_in_all() {
    let mut t = race(&[A, B]);
    t.start();
    t.advance(LAN_HEAD_START_MS - 1);
    let urls: Vec<_> = t.gws.iter().map(|g| g.url.clone()).collect();
    assert_eq!(urls, [format!("ws://{A}"), format!("ws://{B}")]);
    t.advance(1);
    assert_eq!(t.gws.len(), 3);
    assert!(t.last_gw().url.starts_with(RELAY));
    assert!(!t.gw(0).closed && !t.gw(1).closed, "still tried beside it");
    assert_eq!(path_states(&t), ["trying", "trying", "trying"]);
    t.connect(2);
    t.recv(2, welcome());
    assert_eq!((t.status(), path_kind(&t).as_str()), ("open", "relay"));
    // they end without a word and without a second try
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS);
    assert!(t.gw(0).closed && t.gw(1).closed);
    assert_eq!((t.gws.len(), t.status()), (3, "open"));
    assert_eq!(path_states(&t), ["idle", "idle", "ok"]);
}

#[test]
fn many_addresses_are_all_dialed_before_the_relay() {
    let all: Vec<String> = (1..=9).map(|i| format!("10.0.0.{i}:7878")).collect();
    let mut t = race(&all.iter().map(String::as_str).collect::<Vec<_>>());
    t.start();
    t.advance(LAN_HEAD_START_MS);
    assert_eq!(t.gws.len(), 10);
    assert!(t.last_gw().url.starts_with(RELAY));
}

#[test]
fn an_address_that_answers_at_once_is_the_only_one_dialed() {
    let mut t = race(&[A, B]);
    t.start();
    t.advance(40);
    assert_eq!(t.gws.len(), 1);
    t.connect(0);
    t.recv(0, welcome());
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS);
    assert_eq!((t.gws.len(), t.status()), (1, "open"));
}

#[test]
fn when_every_address_failed_early_the_relay_starts_at_once() {
    let mut t = race(&[A, B]);
    t.start();
    t.advance(LAN_STAGGER_MS);
    t.drop_sock(1);
    assert_eq!(t.gws.len(), 2, "the first address is still out");
    t.advance(10);
    t.drop_sock(0);
    assert_eq!(t.gws.len(), 3);
    assert!(t.last_gw().url.starts_with(RELAY));
    assert_eq!(path_states(&t), ["failed", "failed", "trying"]);
}

#[test]
fn a_lan_socket_that_opens_at_400_ms_wins_over_the_relay_still_connecting() {
    let mut t = race(&[A, B]);
    t.start();
    t.advance(400);
    t.open(2); // the relay is on its way
    t.open(1);
    assert!(t.gw(2).closed && t.gw(0).closed);
    t.deliver(1);
    t.recv(1, welcome());
    assert_eq!((t.status(), path_kind(&t).as_str()), ("open", "lan"));
    assert_eq!(t.client.preferred_address(), B);
    assert_eq!(t.gws.len(), 3);
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS * 2);
    t.recv(1, json!({"t":"pong","n":1}));
    assert_eq!((t.gws.len(), t.status()), (3, "open"));
}

#[test]
fn a_lan_socket_that_opens_after_the_relays_welcome_takes_over_and_no_byte_is_lost() {
    let mut t = race(&[A]);
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, Arc::clone(&sink)));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.start();
    t.advance(LAN_HEAD_START_MS);
    t.connect(1);
    t.recv(1, welcome_stream());
    let start = |seq: u64, resume: bool| json!({"t":"stream_start","pane":12,"seq":seq,"cols":40,"rows":5,"resume":resume,"ambiguous_wide":false});
    t.recv(1, start(100, false));
    t.stream(1, StreamKind::Repaint, 12, 0, b"painted\r\n");
    t.stream(1, StreamKind::Live, 12, 100, b"one\r\n");
    assert_eq!(
        t.gws.len(),
        2,
        "the address still opening is not dialed again"
    );
    t.open(0);
    assert!(t.gw(1).closed);
    t.deliver(0);
    t.recv(0, welcome_stream());
    assert_eq!((t.status(), path_kind(&t).as_str()), ("open", "lan"));
    assert_eq!(
        t.gw(0).sent_t("stream"),
        [json!({"t":"stream","pane":12,"after":105})]
    );
    t.recv(0, start(105, true));
    t.stream(0, StreamKind::Live, 12, 105, b"two\r\n");
    let text: Vec<_> = rows(&sink).into_iter().filter(|r| !r.is_empty()).collect();
    assert_eq!(text, ["painted", "one", "two"]);
}

#[test]
fn another_machine_at_the_address_never_costs_the_round_its_relay() {
    // before the relay started
    let mut t = lan_impostor(race(&[A]));
    t.start();
    t.open(0);
    t.deliver(0);
    assert_eq!(t.gws.len(), 2, "the relay at once");
    // while the relay was connecting: it had to make way, and comes back
    let mut u = lan_impostor(race(&[A]));
    u.start();
    u.advance(LAN_HEAD_START_MS);
    u.open(0);
    assert!(u.gw(1).closed);
    u.deliver(0);
    assert_eq!(u.gws.len(), 3);
    // after the relay's welcome: the open connection made way for it
    let mut w = lan_impostor(race(&[A]));
    w.start();
    w.advance(LAN_HEAD_START_MS);
    w.connect(1);
    w.recv(1, welcome());
    w.open(0);
    w.deliver(0);
    assert_eq!(w.gws.len(), 3);
    for (t, relay) in [(&mut t, 1), (&mut u, 2), (&mut w, 2)] {
        assert!(t.gw(0).client_hello.is_none(), "never told who we are");
        assert!(t.client.answered_by().is_some());
        let s = js(t.client.conn_state());
        assert_eq!(s["paths"][0]["state"], "failed");
        assert_eq!(s["paths"][0]["error"], KEY_MISMATCH);
        t.connect(relay);
        t.recv(relay, welcome());
        assert_eq!((t.status(), path_kind(t).as_str()), ("open", "relay"));
        assert!(!t.states.iter().any(|s| status_str(s) == "failed"));
        // and it is not tried beside the relay again
        assert_eq!(t.gws.len(), relay + 1);
    }
}

#[test]
fn a_silent_machine_at_the_address_gives_the_round_back_after_its_handshake_time() {
    let mut t = race(&[A, B]);
    t.start();
    t.advance(LAN_HEAD_START_MS);
    t.open(0); // takes over from the relay, then says nothing
    assert!(t.gw(2).closed);
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS);
    // the relay had its head start already: it is back beside the other address
    assert_eq!(t.gws.len(), 5);
    assert_eq!(t.gw(3).url, format!("ws://{B}"));
    assert!(t.gw(4).url.starts_with(RELAY));
    t.connect(4);
    t.recv(4, welcome());
    assert_eq!(t.status(), "open");
}

#[test]
fn a_relay_that_refuses_leaves_the_round_to_the_addresses_still_out() {
    let mut t = race(&[A]);
    t.start();
    t.advance(LAN_HEAD_START_MS);
    t.close(1, Some("the gateway did not answer"));
    assert_eq!((t.status(), path_kind(&t).as_str()), ("connecting", "lan"));
    assert!(!t.gw(0).closed);
    t.connect(0);
    t.recv(0, welcome());
    assert_eq!((t.status(), path_kind(&t).as_str()), ("open", "lan"));

    // and when they do not answer either, the round is over at their deadline
    let mut u = race(&[A]);
    u.start();
    u.advance(LAN_HEAD_START_MS);
    u.close(1, Some("the gateway did not answer"));
    u.advance(LAN_HANDSHAKE_TIMEOUT_MS - LAN_HEAD_START_MS);
    let s = js(u.client.conn_state());
    assert_eq!(s["status"], "closed");
    assert_eq!(s["paths"][0]["waitedMs"], LAN_HANDSHAKE_TIMEOUT_MS);
    assert_eq!(s["paths"][1]["error"], "the gateway did not answer");
    assert_eq!(s["retryInMs"], backoff_delay(0, 0.5));
}

#[test]
fn a_relay_with_another_key_fails_for_good_once_no_address_is_left() {
    let other = gateway_key().private;
    let build = || {
        let mut t = race(&[A]);
        let paired = t.gateway.private;
        t.set_gateway_for(Box::new(move |url| {
            if url.starts_with("wss://") {
                other
            } else {
                paired
            }
        }));
        t.start();
        t.advance(LAN_HEAD_START_MS);
        t.open(1);
        t.deliver(1);
        assert_eq!(t.status(), "connecting", "the address is still out");
        t
    };
    let mut t = build();
    t.drop_sock(0);
    assert_eq!(js(t.client.conn_state())["failure"], "key_mismatch");
    let mut t = build();
    t.connect(0);
    t.recv(0, welcome());
    assert_eq!(t.status(), "open");
}

#[test]
fn rounds_where_nothing_answers_count_and_give_up_as_before() {
    let mut t = race(&[A, B]);
    t.start();
    t.advance(10 * 60_000);
    let s = js(t.client.conn_state());
    assert_eq!(s["failure"], "gave_up");
    assert_eq!(s["attempt"], MAX_RETRIES);
    // three sockets a round: no path is tried twice
    assert_eq!(t.gws.len(), 3 * (MAX_RETRIES as usize + 1));
    assert!(t.gws.iter().all(|g| g.closed));
}

#[test]
fn stopping_or_cancelling_mid_race_closes_everything_and_leaves_no_path_trying() {
    type Stop = fn(&mut Client, u64, &mut FakeNet);
    let stops: [Stop; 2] = [
        |c, now, net| c.stop(now, net),
        |c, now, net| c.give_up(now, net),
    ];
    for stop in stops {
        for at in [LAN_STAGGER_MS, LAN_HEAD_START_MS] {
            let mut t = race(&[A, B]);
            t.start();
            t.advance(at);
            t.call(stop);
            let n = t.gws.len();
            assert!(t.gws.iter().all(|g| g.closed));
            assert!(!path_states(&t).contains(&"trying".to_string()));
            t.advance(60_000);
            assert_eq!(t.gws.len(), n);
        }
    }
}

#[test]
fn a_pairing_whose_secret_went_out_over_the_relay_finishes_there_then_moves_to_the_lan() {
    let gateway = gateway_key();
    let paired = gateway.private;
    let mut t = setup(Setup {
        addresses: vec![A.into()],
        relay: Some(RELAY.into()),
        retry: false,
        pinned: Some(gateway.public),
        pair: Some("q83vEjRWeJCrze8SNFZ4kA".into()),
        gateway_for: Some(Box::new(move |_| paired)),
        ..Setup::default()
    });
    t.start();
    t.advance(LAN_HEAD_START_MS);
    t.connect(1); // message 3, with the secret, is out
    t.open(0);
    assert!(!t.gw(1).closed, "a one-time secret is never sent twice");
    t.recv(1, welcome());
    assert_eq!(t.status(), "open");
    let lan = t.last();
    assert_eq!((lan, t.gw(lan).url.clone()), (2, format!("ws://{A}")));
    t.connect(lan);
    assert_eq!(t.gw(lan).client_hello.as_ref().unwrap().get("pair"), None);
    t.recv(lan, welcome());
    assert_eq!((t.status(), path_kind(&t).as_str()), ("open", "lan"));
}
