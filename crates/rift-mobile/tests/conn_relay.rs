//! LAN addresses and the relay, ported 1:1 from the app's
//! `mobile-next/test/relay.test.ts` (the path labels are the app's UI and stay
//! there).

mod common;

use common::*;
use rift_mobile::conn::client::*;
use serde_json::json;

const RELAY: &str = "wss://relay.example.com";
const A: &str = "192.168.1.29:7878";
const B: &str = "10.0.0.5:7878";

fn relay_setup(s: Setup) -> T {
    setup(Setup {
        addresses: if s.addresses == Setup::default().addresses {
            vec![A.into(), B.into()]
        } else {
            s.addresses
        },
        relay: s.relay,
        ..s
    })
}

fn std_setup() -> T {
    relay_setup(Setup {
        relay: Some(RELAY.into()),
        ..Setup::default()
    })
}

fn relay_url(t: &T) -> String {
    format!(
        "{RELAY}/connect?id={}",
        rift_remote::registry::routing_id(&t.gateway.public)
    )
}

#[test]
fn routing_id_is_base64url_of_the_first_16_bytes_of_sha256_of_the_key() {
    let link = include_str!("../../rift-remote/fixtures/pairing-link-relay.txt");
    let l = rift_mobile::conn::link::parse_pair_link(link).unwrap();
    let key = rift_remote::registry::decode_key(&l.key).unwrap();
    let id = rift_remote::registry::routing_id(&key);
    assert_eq!(id.len(), 22);
    assert!(
        id.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    );
    assert_eq!(
        relay_connect_url(l.relay.as_deref().unwrap(), &key),
        format!("wss://relay.example.com/connect?id={id}")
    );
}

#[test]
fn tries_each_lan_address_for_1_5_s_then_the_relay_with_the_same_handshake_and_pinning() {
    let mut t = std_setup();
    t.start();
    assert_eq!(t.last_gw().url, "ws://192.168.1.29:7878");
    let s = js(t.state());
    assert_eq!(s["status"], "connecting");
    assert_eq!(s["path"], json!({"kind":"lan","address":A}));
    t.open(0); // a stalled handshake
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS - 1);
    assert_eq!(t.gws.len(), 1);
    t.advance(1);
    assert!(t.gw(0).closed);
    assert_eq!(t.last_gw().url, "ws://10.0.0.5:7878");
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS); // TCP connect hangs: same deadline
    assert_eq!(t.gws.len(), 3);
    assert_eq!(t.last_gw().url, relay_url(&t));
    t.connect(2);
    assert_eq!(
        t.gw(2).client_hello,
        Some(json!({"v":2,"name":"Sam's iPhone","platform":"ios"}))
    );
    t.recv(2, welcome());
    let s = js(t.client.conn_state());
    assert_eq!(s["status"], "open");
    assert_eq!(s["path"], json!({"kind":"relay","url":RELAY}));
    assert_eq!(
        t.client.preferred_path(),
        Endpoint::Relay { url: RELAY.into() }
    );
    assert_eq!(t.client.preferred_address(), A);
}

#[test]
fn gives_the_relay_its_own_deadline_then_backs_off_and_starts_the_next_round_at_the_first_address()
{
    let mut t = relay_setup(Setup {
        addresses: vec![A.into()],
        relay: Some(RELAY.into()),
        ..Setup::default()
    });
    t.start();
    t.drop_sock(0);
    assert_eq!(t.last_gw().url, relay_url(&t));
    t.open(1);
    t.advance(RELAY_HANDSHAKE_TIMEOUT_MS - 1);
    assert!(!t.gw(1).closed);
    t.advance(1);
    assert!(t.gw(1).closed);
    let s = t.client.conn_state().clone();
    assert_eq!(
        (status_str(&s), s.retry_in_ms),
        ("closed", Some(backoff_delay(0, 0.5)))
    );
    t.advance(backoff_delay(0, 0.5));
    assert_eq!(t.gws.len(), 3);
    assert_eq!(t.last_gw().url, "ws://192.168.1.29:7878");
}

#[test]
fn keeps_the_8_s_deadline_on_lan_addresses_when_there_is_no_relay_to_fall_back_on() {
    let mut t = relay_setup(Setup::default());
    t.start();
    t.open(0);
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS);
    assert_eq!(t.gws.len(), 1);
    t.advance(HANDSHAKE_TIMEOUT_MS - LAN_HANDSHAKE_TIMEOUT_MS);
    assert_eq!(t.gws.len(), 2);
}

#[test]
fn starts_at_the_last_good_path_the_relay_after_it_worked_or_when_the_record_says_so() {
    let mut a = std_setup();
    a.start();
    a.drop_sock(0);
    a.drop_sock(1);
    a.connect(2);
    a.recv(2, welcome());
    // (this round tried the LAN addresses: nothing is probed beside the relay)
    assert_eq!(a.gws.len(), 3);
    a.drop_sock(2);
    a.advance(backoff_delay(0, 0.5));
    assert_eq!(a.last_gw().url, relay_url(&a));

    let mut b = relay_setup(Setup {
        relay: Some(RELAY.into()),
        prefer_relay: true,
        ..Setup::default()
    });
    b.start();
    assert_eq!(b.last_gw().url, relay_url(&b));
}

#[test]
fn refuses_an_impostor_behind_the_relay_pinning_is_end_to_end() {
    let other = gateway_key().private;
    let mut t = relay_setup(Setup {
        addresses: vec![A.into()],
        relay: Some(RELAY.into()),
        gateway_for: Some(Box::new(move |_| other)),
        ..Setup::default()
    });
    t.start();
    t.drop_sock(0);
    assert_eq!(t.last_gw().url, relay_url(&t));
    t.open(1);
    t.deliver(1);
    assert!(t.gw(1).client_hello.is_none());
    assert_eq!(js(t.client.conn_state())["failure"], "key_mismatch");
}

#[test]
fn restart_drops_an_open_relay_socket_and_goes_lan_first_with_the_backoff_reset() {
    let mut t = relay_setup(Setup {
        relay: Some(RELAY.into()),
        prefer_relay: true,
        ..Setup::default()
    });
    t.start();
    t.connect(0);
    t.recv(0, welcome());
    assert_eq!(t.status(), "open");
    t.call(|c, now, net| c.restart(now, net, true));
    assert!(t.gw(0).closed);
    assert_eq!(t.last_gw().url, "ws://192.168.1.29:7878");
    let s = t.client.conn_state().clone();
    assert_eq!((status_str(&s), s.attempt), ("connecting", 0));
    let i = t.last();
    t.connect(i);
    t.recv(i, welcome());
    assert_eq!(
        t.client.preferred_path(),
        Endpoint::Lan { address: A.into() }
    );
}

#[test]
fn restart_resets_the_backoff_after_failed_rounds() {
    let mut t = relay_setup(Setup {
        addresses: vec![A.into()],
        ..Setup::default()
    });
    t.start();
    for _ in 0..4 {
        let i = t.last();
        t.drop_sock(i);
        let d = t.client.conn_state().retry_in_ms.unwrap();
        t.advance(d);
    }
    assert_eq!(t.client.conn_state().attempt, 4);
    t.call(|c, now, net| c.restart(now, net, true));
    let s = t.client.conn_state().clone();
    assert_eq!((status_str(&s), s.attempt), ("connecting", 0));
    let i = t.last();
    t.drop_sock(i);
    assert_eq!(
        t.client.conn_state().retry_in_ms,
        Some(backoff_delay(0, 0.5))
    );
    assert_eq!(t.gws.len(), 6);
}

#[test]
fn restart_without_lan_first_starts_at_the_last_good_path_a_refused_client_stays_failed() {
    let mut a = relay_setup(Setup {
        relay: Some(RELAY.into()),
        prefer_relay: true,
        ..Setup::default()
    });
    a.start();
    a.call(|c, now, net| c.restart(now, net, false));
    assert_eq!(a.last_gw().url, relay_url(&a));

    let mut b = relay_setup(Setup {
        addresses: vec![A.into()],
        ..Setup::default()
    });
    b.start();
    b.connect(0);
    b.recv(
        0,
        json!({"t":"error","code":"auth","message":"this device is not paired"}),
    );
    assert_eq!(b.status(), "failed");
    b.call(|c, now, net| c.restart(now, net, true));
    assert_eq!(b.gws.len(), 1);
}

#[test]
fn suspend_offline_closes_and_never_retries_until_restart() {
    let mut t = std_setup();
    t.start();
    t.connect(0);
    t.recv(0, welcome());
    t.call(|c, now, net| c.suspend(now, net, ConnStatus::Offline));
    assert!(t.gw(0).closed);
    let s = t.client.conn_state().clone();
    assert_eq!((status_str(&s), s.retry_in_ms), ("offline", None));
    t.advance(10 * 60_000);
    assert_eq!(t.gws.len(), 1);
    t.call(|c, now, net| c.restart(now, net, true));
    assert_eq!(t.gws.len(), 2);
}

#[test]
fn pairs_over_the_relay_when_no_address_answers_one_pass_then_unreachable() {
    let mut a = relay_setup(Setup {
        relay: Some(RELAY.into()),
        retry: false,
        ..Setup::default()
    });
    a.start();
    a.drop_sock(0);
    a.drop_sock(1);
    assert_eq!(a.last_gw().url, relay_url(&a));
    a.connect(2);
    a.recv(2, welcome());
    assert_eq!(a.status(), "open");

    let mut b = relay_setup(Setup {
        relay: Some(RELAY.into()),
        retry: false,
        ..Setup::default()
    });
    b.start();
    b.drop_sock(0);
    b.drop_sock(1);
    b.drop_sock(2);
    assert_eq!(js(b.client.conn_state())["failure"], "unreachable");
    assert_eq!(b.gws.len(), 3);
}

// --- the computer's addresses from its welcome ----------------------------------

const NOW: &str = "172.16.10.63:7878";
const OLD: &str = "192.168.0.149:7878";

/// Paired at home (one stale address), connected over the relay.
fn over_relay() -> T {
    let mut t = relay_setup(Setup {
        addresses: vec![OLD.into()],
        relay: Some(RELAY.into()),
        prefer_relay: true,
        ..Setup::default()
    });
    t.start();
    assert_eq!(t.last_gw().url, relay_url(&t));
    t.connect(0);
    t
}

fn to(t: &T, address: &str) -> Vec<usize> {
    let url = format!("ws://{address}");
    (0..t.gws.len()).filter(|&i| t.gws[i].url == url).collect()
}

fn welcome_with(addresses: &[&str]) -> serde_json::Value {
    let mut w = welcome_stream();
    w["addresses"] = json!(addresses);
    w
}

#[test]
fn over_the_relay_a_new_address_that_answers_takes_the_connection_over_the_stream_following() {
    let mut t = over_relay();
    let sink = std::sync::Arc::new(std::sync::Mutex::new(rift_mobile::Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 7, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(7)));
    t.recv(0, welcome_with(&[NOW]));
    let s = js(t.client.conn_state());
    assert_eq!(
        (s["status"].clone(), s["path"]["kind"].clone()),
        (json!("open"), json!("relay"))
    );
    // the round went straight to the relay: every LAN address is opened beside it
    let probe = to(&t, NOW)[0];
    let old = to(&t, OLD)[0];
    assert_eq!(t.client.lan_addresses(), [NOW, OLD]);
    t.connect(probe); // reachable: the same socket carries the handshake
    assert!(t.gw(0).closed);
    assert!(t.gw(old).closed);
    assert_eq!(t.gws.len(), 3);
    t.recv(probe, welcome_with(&[NOW]));
    let s = js(t.client.conn_state());
    assert_eq!(s["path"], json!({"kind":"lan","address":NOW}));
    assert_eq!(
        t.client.preferred_path(),
        Endpoint::Lan {
            address: NOW.into()
        }
    );
    assert_eq!(t.client.preferred_address(), NOW);
    assert_eq!(t.gw(probe).sent_t("stream").len(), 1);
    // on the LAN: nothing more to try
    assert_eq!(t.gws.len(), 3);
}

#[test]
fn over_the_relay_addresses_that_do_not_answer_leave_the_relay_as_it_was() {
    let mut t = over_relay();
    t.recv(0, welcome_with(&[NOW]));
    let probes = [to(&t, NOW), to(&t, OLD)].concat();
    assert_eq!(probes.len(), 2);
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS);
    assert!(probes.iter().all(|&p| t.gw(p).closed));
    assert!(!t.gw(0).closed);
    let s = js(t.client.conn_state());
    assert_eq!(
        (s["status"].clone(), s["path"]["kind"].clone()),
        (json!("open"), json!("relay"))
    );
    // a later answer from one changes nothing
    t.open(probes[0]);
    assert!(!t.gw(0).closed);
    assert_eq!(t.gws.len(), 3);
    // the next round starts at the relay (the path that worked), the new address in it
    assert_eq!(
        t.client.preferred_path(),
        Endpoint::Relay { url: RELAY.into() }
    );
    assert_eq!(t.client.lan_addresses(), [NOW, OLD]);
}

#[test]
fn a_round_that_went_straight_to_the_relay_probes_the_known_addresses_with_no_new_ones() {
    let mut t = over_relay();
    t.recv(0, welcome());
    let probe = to(&t, OLD)[0];
    t.connect(probe);
    assert!(t.gw(0).closed);
    t.recv(probe, welcome());
    assert_eq!(
        js(t.client.conn_state())["path"],
        json!({"kind":"lan","address":OLD})
    );
}

#[test]
fn a_round_that_tried_the_lan_addresses_first_opens_only_new_ones_beside_the_relay() {
    let mut t = relay_setup(Setup {
        addresses: vec![OLD.into()],
        relay: Some(RELAY.into()),
        ..Setup::default()
    });
    t.start();
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS); // the old address does not answer
    let relay = t.last();
    assert_eq!(t.gw(relay).url, relay_url(&t));
    t.connect(relay);
    t.recv(relay, welcome_with(&[OLD]));
    assert_eq!(t.gws.len(), 2);
    t.recv(relay, welcome_with(&[NOW, OLD]));
    assert_eq!(t.gws.len(), 3);
    assert_eq!(t.last_gw().url, format!("ws://{NOW}"));
    // it answers: the connection moves to it (its handshake decides from here)
    let i = t.last();
    t.open(i);
    assert_eq!(t.status(), "connecting");
}

#[test]
fn a_probe_still_waiting_when_the_connection_ends_is_closed_with_it() {
    let mut t = over_relay();
    t.recv(0, welcome_with(&[NOW]));
    let probe = t.last();
    t.call(|c, now, net| c.stop(now, net));
    assert!(t.gw(probe).closed);
    t.open(probe);
    assert_eq!(t.status(), "closed");
}

#[test]
fn over_lan_the_addresses_are_kept_for_later_rounds_with_nothing_opened() {
    let mut t = relay_setup(Setup {
        addresses: vec![OLD.into()],
        relay: Some(RELAY.into()),
        ..Setup::default()
    });
    t.start();
    t.connect(0);
    t.recv(0, welcome_with(&[OLD]));
    assert_eq!(t.gws.len(), 1);
    t.recv(0, welcome_with(&[NOW, OLD]));
    assert_eq!(t.gws.len(), 1);
    assert_eq!(t.client.lan_addresses(), [NOW, OLD]);
    assert_eq!(t.client.preferred_address(), OLD);
}

#[test]
fn keeps_the_welcomes_addresses_and_a_few_old_ones() {
    let old: Vec<String> = (1..=5).map(|i| format!("10.0.0.{i}:7878")).collect();
    let mut t = relay_setup(Setup {
        addresses: old.clone(),
        ..Setup::default()
    });
    t.start();
    t.connect(0);
    t.recv(0, welcome_with(&[NOW]));
    let mut want = vec![NOW.to_string()];
    want.extend(old[..MAX_KEPT_ADDRESSES - 1].iter().cloned());
    assert_eq!(t.client.lan_addresses(), want);
    // the connected address is still the one it is on
    assert_eq!(t.client.preferred_address(), old[0]);
}
