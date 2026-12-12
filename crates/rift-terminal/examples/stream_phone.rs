//! A phone that follows a pane's byte stream (feature `stream`) into its own
//! terminal, for checking a live gateway end to end.
//!
//! ```sh
//! cargo run -p rift-terminal --example stream_phone -- KEYFILE LINK STEPS
//! ```
//!
//! KEYFILE holds the device's private key (created, and the link's secret
//! used to pair, on first use). The phone dials the link's first LAN
//! address, follows the first pane of the topology (`stream`, `after`
//! null) and runs STEPS, comma-separated, in order; it reads the stream
//! throughout except during `stall`:
//!
//! - `follow:MS`: read for MS milliseconds.
//! - `touch:PATH`: create PATH (a scripted window `wait_file`s on it).
//! - `wait:PATH`: read until PATH exists (a scripted window wrote it).
//! - `save:PATH`: write the phone's terminal as text to PATH and its digest
//!   to PATH.digest (`rift_pty::stream::text_digest`, which the window's
//!   `dump` prints as `term_digest`).
//! - `compare`: ask for the stream again without `after` (a fresh repaint
//!   of the window's terminal now) into a second terminal; prints `EQUAL`
//!   or the differences, and goes on with the fresh one.
//! - `reconnect`: close the connection, connect again and ask with `after`
//!   = the last offset applied: prints whether it resumed.
//! - `stall:MS`: read nothing for MS milliseconds (the window keeps
//!   writing: past 1 MiB unsent the gateway starts over fresh).
//!
//! Every `stream_start` (with `resume`), `stream_resize` and `stream_end`
//! is printed. Exits 1 when the connection fails, 4 when a `compare`
//! differed or a `reconnect` did not resume.

use rift_pty::stream::{MAX_REPAINT_HISTORY, Replica, differences, text_digest, text_lines};
use rift_remote::protocol::{ClientHello, StreamKind, parse_stream_frame};
use rift_remote::registry;
use rift_remote::transport::{self, Channel, Recv};
use serde_json::{Value, json};
use std::net::TcpStream;
use std::time::{Duration, Instant};

type Ch = Channel<TcpStream>;

struct Phone {
    ch: Ch,
    pane: u64,
    term: Option<Replica>,
    /// The repaint arriving after a fresh `stream_start`: its terminal and
    /// the bytes so far (fed once the first live frame or JSON follows).
    pending: Option<(Replica, Vec<u8>)>,
    /// The stream offset of the next live byte.
    pos: u64,
    starts: Vec<bool>,
    t0: Instant,
}

impl Phone {
    fn say(&self, what: &str) {
        println!("{:>8.3}s {what}", self.t0.elapsed().as_secs_f64());
    }

    fn send(&mut self, v: Value) {
        self.say(&format!("→ {v}"));
        assert!(self.ch.send(&v.to_string()), "send failed");
    }

    /// The repaint is complete once anything else arrives, or nothing.
    fn settle(&mut self) {
        if let Some((mut t, repaint)) = self.pending.take() {
            t.feed(&repaint);
            self.say(&format!("repaint applied ({} bytes)", repaint.len()));
            self.term = Some(t);
        }
    }

    /// Read until `until` (a connection that ends exits).
    fn read(&mut self, until: Instant) {
        while Instant::now() < until {
            match self.ch.recv() {
                Recv::Msg(m) => {
                    self.settle();
                    let v: Value = serde_json::from_slice(&m).unwrap();
                    self.on_json(v);
                }
                Recv::Stream(f) => {
                    let (kind, pane, seq, bytes) = parse_stream_frame(&f).expect("a valid frame");
                    assert_eq!(pane, self.pane, "a frame of another pane");
                    match kind {
                        StreamKind::Repaint => {
                            let (_, r) = self.pending.as_mut().expect("a repaint after a start");
                            assert_eq!(seq, r.len() as u64, "repaint out of order");
                            r.extend_from_slice(bytes);
                        }
                        StreamKind::Live => {
                            self.settle();
                            assert_eq!(seq, self.pos, "live bytes out of order");
                            self.pos += bytes.len() as u64;
                            if let Some(t) = self.term.as_mut() {
                                t.feed(bytes);
                            }
                        }
                    }
                }
                // the gateway sends a repaint's frames back to back: a
                // quiet read after them ends it
                Recv::Idle => self.settle(),
                Recv::Alive | Recv::Partial => {}
                other => {
                    self.say(&format!("connection ended: {other:?}"));
                    std::process::exit(1);
                }
            }
        }
    }

    fn on_json(&mut self, v: Value) {
        match v["t"].as_str() {
            Some("stream_start") => {
                self.say(&format!("← {v}"));
                let resume = v["resume"] == true;
                self.starts.push(resume);
                self.pos = v["seq"].as_u64().unwrap();
                let wide = v["ambiguous_wide"] == true;
                if resume {
                    if let Some(t) = self.term.as_mut() {
                        t.set_ambiguous_wide(wide);
                    }
                } else {
                    let cols = v["cols"].as_u64().unwrap() as usize;
                    let rows = v["rows"].as_u64().unwrap() as usize;
                    // as much history as the phone keeps for the pane
                    let scrollback = v["scrollback"].as_u64().and_then(|s| u32::try_from(s).ok());
                    let mut t =
                        Replica::new(cols, rows, rift_remote::stream_history_cap(scrollback));
                    t.set_ambiguous_wide(wide);
                    self.pending = Some((t, Vec::new()));
                    self.term = None;
                }
            }
            Some("stream_resize") => {
                self.say(&format!("← {v}"));
                assert_eq!(v["seq"].as_u64(), Some(self.pos), "resize out of order");
                if let Some(t) = self.term.as_mut() {
                    t.resize(
                        v["cols"].as_u64().unwrap() as usize,
                        v["rows"].as_u64().unwrap() as usize,
                    );
                }
            }
            Some("stream_end") | Some("error") => self.say(&format!("← {v}")),
            _ => {}
        }
    }

    fn term(&self) -> &Replica {
        self.term.as_ref().expect("a stream started")
    }
}

fn connect(addr: &str, key: &[u8; 32], pinned: &[u8; 32], pair: Option<String>) -> Ch {
    let stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let (ws, _) = tungstenite::client(format!("ws://{addr}/"), stream).expect("upgrade");
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let hello = ClientHello {
        v: 2,
        name: "Stream Check Phone".into(),
        platform: "test".into(),
        pair,
        role: None,
        started: None,
    };
    let (mut ch, _) = transport::connect(ws, key, pinned, &hello, 4 << 20).expect("handshake");
    ch.accept_streams();
    ch
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [keyfile, link, steps] = args.as_slice() else {
        eprintln!("usage: stream_phone KEYFILE LINK STEPS");
        std::process::exit(2);
    };
    let query = link
        .strip_prefix("rift-remote://pair?")
        .expect("a rift-remote://pair link");
    let param = |k: &str| {
        query
            .split('&')
            .find_map(|kv| kv.strip_prefix(&format!("{k}=")))
            .unwrap_or_default()
            .replace("%2C", ",")
            .replace("%3A", ":")
    };
    let pinned = registry::decode_key(&param("k")).expect("k is a 32-byte key");
    let addr = param("a")
        .split(',')
        .next()
        .expect("a LAN address in the link")
        .to_string();
    let (key, pair) = match std::fs::read(keyfile) {
        Ok(k) => (k.try_into().expect("a 32-byte key file"), None),
        Err(_) => {
            let k = transport::generate_private_key().unwrap();
            std::fs::write(keyfile, k).unwrap();
            (k, Some(param("s")))
        }
    };
    let mut ch = connect(&addr, &key, &pinned, pair);
    // the welcome, then the topology
    let mut welcome = None;
    let mut pane = None;
    let deadline = Instant::now() + Duration::from_secs(10);
    while pane.is_none() && Instant::now() < deadline {
        if let Recv::Msg(m) = ch.recv() {
            let v: Value = serde_json::from_slice(&m).unwrap();
            match v["t"].as_str() {
                Some("welcome") => welcome = Some(v),
                Some("topology") => pane = v["windows"][0]["tabs"][0]["panes"][0]["id"].as_u64(),
                _ => {}
            }
        }
    }
    let welcome = welcome.expect("a welcome");
    assert!(
        welcome["features"]
            .as_array()
            .is_some_and(|f| f.contains(&json!("stream"))),
        "the gateway does not stream: {welcome}"
    );
    let mut phone = Phone {
        ch,
        pane: pane.expect("a pane in the topology"),
        term: None,
        pending: None,
        pos: 0,
        starts: Vec::new(),
        t0: Instant::now(),
    };
    let pane = phone.pane;
    phone.send(json!({"t":"stream","pane":pane,"after":null}));
    let mut failed = false;
    for step in steps.split(',').filter(|s| !s.is_empty()) {
        phone.say(&format!("step {step}"));
        let (op, arg) = step.split_once(':').unwrap_or((step, ""));
        match op {
            "follow" => {
                let ms: u64 = arg.parse().expect("follow:MS");
                phone.read(Instant::now() + Duration::from_millis(ms));
            }
            "touch" => std::fs::write(arg, b"go").unwrap(),
            "wait" => {
                let deadline = Instant::now() + Duration::from_secs(120);
                while !std::path::Path::new(arg).exists() {
                    assert!(Instant::now() < deadline, "{arg} never came");
                    phone.read(Instant::now() + Duration::from_millis(50));
                }
            }
            "save" => {
                let t = phone.term();
                let text = text_lines(t.term(), MAX_REPAINT_HISTORY).join("\n");
                std::fs::write(arg, text + "\n").unwrap();
                let digest = text_digest(t.term(), MAX_REPAINT_HISTORY);
                std::fs::write(format!("{arg}.digest"), &digest).unwrap();
                phone.say(&format!("saved {arg}: term_digest={digest}"));
            }
            "compare" => {
                let live = phone.term.take().expect("a stream started");
                phone.send(json!({"t":"stream","pane":pane,"after":null}));
                let deadline = Instant::now() + Duration::from_secs(10);
                while phone.term.is_none() {
                    assert!(Instant::now() < deadline, "no fresh repaint");
                    phone.read(Instant::now() + Duration::from_millis(50));
                }
                let d = differences(phone.term().term(), live.term(), MAX_REPAINT_HISTORY);
                if d.is_empty() {
                    phone.say(
                        "compare: EQUAL (the stream followed = a fresh repaint of the window)",
                    );
                } else {
                    failed = true;
                    phone.say(&format!("compare: DIFFERENT {d:#?}"));
                }
            }
            "reconnect" => {
                let after = phone.pos;
                let before = phone.starts.len();
                let old = std::mem::replace(&mut phone.ch, connect(&addr, &key, &pinned, None));
                old.close();
                phone.send(json!({"t":"stream","pane":pane,"after":after}));
                let deadline = Instant::now() + Duration::from_secs(10);
                while phone.starts.len() == before {
                    assert!(Instant::now() < deadline, "no stream_start");
                    phone.read(Instant::now() + Duration::from_millis(50));
                }
                let resumed = phone.starts[before];
                phone.say(&format!("reconnect after {after}: resume={resumed}"));
                failed |= !resumed;
            }
            "stall" => {
                let ms: u64 = arg.parse().expect("stall:MS");
                let before = phone.starts.len();
                std::thread::sleep(Duration::from_millis(ms));
                phone.read(Instant::now() + Duration::from_secs(3));
                let fresh = phone.starts[before..].iter().filter(|r| !**r).count();
                phone.say(&format!("stall {ms} ms: fresh starts since = {fresh}"));
            }
            other => panic!("unknown step {other}"),
        }
    }
    phone.ch.close();
    if failed {
        std::process::exit(4);
    }
}
