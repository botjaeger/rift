//! The connection on its own thread over real sockets: a gateway on
//! 127.0.0.1 (rift-remote's own handshake and channel) welcomes the phone,
//! streams a pane, drops the connection, and is followed again with
//! `after` on the next one.

use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rift_mobile::Pane;
use rift_mobile::conn::client::{HelloInfo, Options};
use rift_mobile::conn::runtime::Conn;
use rift_remote::protocol::{StreamKind, stream_frame};
use rift_remote::transport::{self, Channel, Recv};
use serde_json::{Value, json};

fn text(p: &Arc<Mutex<Pane>>) -> Vec<String> {
    let p = p.lock().unwrap();
    (0..p.total_rows()).map(|i| p.row_text(i)).collect()
}

/// The gateway's side of one connection: handshake, welcome, then the
/// phone's `stream` request.
fn accept(listener: &TcpListener, key: &[u8; 32]) -> (Channel<std::net::TcpStream>, Value) {
    let (s, _) = listener.accept().unwrap();
    let mut ws = tungstenite::accept(s).unwrap();
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let hello = br#"{"v":2,"host":"test-mac","os":"macos","version":"0.0.0"}"#;
    let (noise, _) =
        transport::respond(&mut ws, key, hello, Instant::now() + Duration::from_secs(5)).unwrap();
    let mut ch = Channel::new(ws, noise, 64 * 1024);
    let welcome = json!({"t":"welcome","v":2,"host":"test-mac","os":"macos","version":"0.0.0","device":"d1","permission":"operate","features":["stream"]});
    assert!(ch.send(&welcome.to_string()));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "no stream request");
        if let Recv::Msg(m) = ch.recv() {
            let v: Value = serde_json::from_slice(&m).unwrap();
            if v["t"] == "stream" {
                return (ch, v);
            }
        }
    }
}

#[test]
fn streams_a_pane_over_a_real_socket_and_resumes_after_a_drop() {
    let gw_private = transport::generate_private_key().unwrap();
    let gw_public = transport::public_key(&gw_private);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let gateway = std::thread::spawn(move || {
        let (mut ch, ask) = accept(&listener, &gw_private);
        assert_eq!(ask, json!({"t":"stream","pane":12,"after":null}));
        let start = json!({"t":"stream_start","pane":12,"seq":1000,"cols":40,"rows":5,"resume":false,"ambiguous_wide":false});
        assert!(ch.send(&start.to_string()));
        assert!(ch.send_stream(&stream_frame(
            StreamKind::Repaint,
            12,
            0,
            b"from the repaint\r\n"
        )));
        assert!(ch.send_stream(&stream_frame(StreamKind::Live, 12, 1000, b"hello\r\n")));
        std::thread::sleep(Duration::from_millis(300));
        ch.close();
        // the phone comes back and resumes after the 7 bytes it holds
        let (mut ch, ask) = accept(&listener, &gw_private);
        let resume = json!({"t":"stream_start","pane":12,"seq":1007,"cols":40,"rows":5,"resume":true,"ambiguous_wide":false});
        assert!(ch.send(&resume.to_string()));
        assert!(ch.send_stream(&stream_frame(StreamKind::Live, 12, 1007, b"again\r\n")));
        let _ = done_rx.recv_timeout(Duration::from_secs(20));
        ask
    });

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
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    conn.attach(12, Arc::clone(&sink));
    conn.follow(Some(12));
    conn.start();

    let mut statuses = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !text(&sink).iter().any(|r| r == "again") {
        assert!(
            Instant::now() < deadline,
            "no resume: {statuses:?} {:?}",
            text(&sink)
        );
        if let Some(e) = conn.next_event(Duration::from_millis(50)) {
            let v: Value = serde_json::from_str(&e).unwrap();
            if v["e"] == "state" {
                let s = v["state"]["status"].as_str().unwrap().to_string();
                if statuses.last() != Some(&s) {
                    statuses.push(s);
                }
            }
        }
    }
    let rows = text(&sink);
    assert!(rows.iter().any(|r| r == "from the repaint"), "{rows:?}");
    assert!(rows.iter().any(|r| r == "hello"), "{rows:?}");
    assert_eq!(
        statuses,
        ["idle", "connecting", "open", "closed", "connecting", "open"],
        "dropped, backed off, reconnected"
    );
    assert!(conn.digest(12).is_some_and(|d| d.len() == 16));
    assert!(
        conn.send(r#"{"t":"forget"}"#),
        "the app's messages go out while open"
    );
    done_tx.send(()).unwrap();
    let ask = gateway.join().unwrap();
    assert_eq!(ask, json!({"t":"stream","pane":12,"after":1007}));
    drop(conn);
}

/// The hello says when its connection object was made, the same on every
/// reconnect of that object: the gateway keeps the newest object's session
/// and ends those a reloaded app left behind.
#[test]
fn the_hello_names_when_its_connection_object_was_made() {
    let gw_private = transport::generate_private_key().unwrap();
    let gw_public = transport::public_key(&gw_private);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let before = rift_mobile::conn::runtime::now_ms();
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
    let after = rift_mobile::conn::runtime::now_ms();
    conn.start();
    let mut seen = Vec::new();
    for _ in 0..2 {
        let (s, _) = listener.accept().unwrap();
        let mut ws = tungstenite::accept(s).unwrap();
        ws.get_ref()
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let hello = br#"{"v":2,"host":"test-mac","os":"macos","version":"0.0.0"}"#;
        let (_, payload) = transport::respond(
            &mut ws,
            &gw_private,
            hello,
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
        let v: Value = serde_json::from_slice(&payload).unwrap();
        seen.push(v["started"].as_u64().expect("started"));
        // dropped before the welcome: the object dials again
        drop(ws);
    }
    assert!((before..=after).contains(&seen[0]), "{seen:?}");
    assert_eq!(seen[0], seen[1], "the same object on its reconnect");
    conn.stop();
}

fn conn_to(addresses: Vec<String>, relay: Option<String>, gateway_key: [u8; 32]) -> Conn {
    Conn::new(Options {
        addresses,
        relay,
        prefer_relay: false,
        identity: transport::generate_private_key().unwrap(),
        gateway_key,
        hello: HelloInfo {
            name: "test phone".into(),
            platform: "test".into(),
            pair: None,
            started: None,
        },
        // the longest backoff: a reconnect that waited for it shows
        random: Box::new(|| 1.0),
        retry: true,
    })
    .unwrap()
}

/// Two addresses that take the TCP connection and never say a word: the
/// relay is dialed after the head start, not after their deadlines.
#[test]
fn the_relay_is_dialed_beside_addresses_that_never_answer() {
    let gw_private = transport::generate_private_key().unwrap();
    let dead = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
    let relay = TcpListener::bind("127.0.0.1:0").unwrap();
    let conn = conn_to(
        dead.iter()
            .map(|l| l.local_addr().unwrap().to_string())
            .collect(),
        Some(format!("ws://{}", relay.local_addr().unwrap())),
        transport::public_key(&gw_private),
    );
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    conn.attach(12, sink);
    conn.follow(Some(12));
    let at = Instant::now();
    conn.start();
    let (_ch, _) = accept(&relay, &gw_private);
    let took = at.elapsed();
    println!("welcomed over the relay after {took:?}");
    assert!(took >= Duration::from_millis(250), "{took:?}");
    assert!(took < Duration::from_millis(1_500), "{took:?}");
}

/// The gateway stops answering without closing the socket, as after the app
/// was suspended: the check replaces the connection.
#[test]
fn a_check_replaces_a_connection_whose_gateway_went_silent() {
    let gw_private = transport::generate_private_key().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let conn = conn_to(
        vec![listener.local_addr().unwrap().to_string()],
        None,
        transport::public_key(&gw_private),
    );
    conn.attach(12, Arc::new(Mutex::new(Pane::new(80, 24))));
    conn.follow(Some(12));
    conn.start();
    let (_silent, _) = accept(&listener, &gw_private);
    let at = Instant::now();
    conn.check();
    let (_ch, _) = accept(&listener, &gw_private);
    let took = at.elapsed();
    println!("reconnected {took:?} after the check");
    assert!(took >= Duration::from_millis(1_900), "{took:?}");
    assert!(took < Duration::from_millis(3_500), "{took:?}");
}
