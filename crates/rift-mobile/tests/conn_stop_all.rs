//! `stop_all` (its own test binary: it stops every connection in the
//! process, a parallel test's too).

use std::net::TcpListener;
use std::time::{Duration, Instant};

use rift_mobile::conn::client::{HelloInfo, Options};
use rift_mobile::conn::runtime::{Conn, stop_all};
use rift_remote::transport::{self, Channel, Recv};
use serde_json::json;

/// A JS reload leaves its connection objects unfreed: the next runtime's
/// `stop_all` closes their sockets, and they do not dial again.
#[test]
fn stop_all_closes_a_left_behind_connection_and_it_stays_closed() {
    let gw_private = transport::generate_private_key().unwrap();
    let gw_public = transport::public_key(&gw_private);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let conn = Conn::new(Options {
        addresses: vec![format!("127.0.0.1:{port}")],
        relay: None,
        prefer_relay: false,
        identity: transport::generate_private_key().unwrap(),
        gateway_key: gw_public,
        hello: HelloInfo {
            name: "test phone".into(),
            platform: "test".into(),
            pair: None,
            started: None,
        },
        random: Box::new(|| 0.0),
        retry: true,
    })
    .unwrap();
    conn.start();
    let (s, _) = listener.accept().unwrap();
    let mut ws = tungstenite::accept(s).unwrap();
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let hello = br#"{"v":2,"host":"test-mac","os":"macos","version":"0.0.0"}"#;
    let (noise, _) = transport::respond(
        &mut ws,
        &gw_private,
        hello,
        Instant::now() + Duration::from_secs(5),
    )
    .unwrap();
    let mut ch = Channel::new(ws, noise, 64 * 1024);
    let welcome = json!({"t":"welcome","v":2,"host":"test-mac","os":"macos","version":"0.0.0","device":"d1","permission":"operate","features":[]});
    assert!(ch.send(&welcome.to_string()));
    // the runtime that owned it is gone; a new one starts
    std::thread::sleep(Duration::from_millis(200));
    stop_all();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "the socket stayed open");
        if let Recv::Closed = ch.recv() {
            break;
        }
    }
    // no new dial within its first retry's time
    listener.set_nonblocking(true).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert!(listener.accept().is_err(), "it dialed again");
    drop(conn);
}
