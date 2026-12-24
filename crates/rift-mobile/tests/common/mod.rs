//! A fake Rift gateway behind fake sockets, a fake clock, and the client
//! between them: the port of the app's `mobile-next/test/helpers/gateway.ts`
//! and the setups of its client tests. Every socket the client opens gets
//! a gateway with the key `gateway_for(url)` gives; its handshake replies
//! wait in a queue until the test calls `deliver`.

#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use rift_mobile::Pane;
use rift_mobile::conn::client::{
    Client, ConnState, Event, HelloInfo, Net, Options, SockEvent, SockId,
};
use rift_remote::protocol::{StreamKind, stream_frame};
use rift_remote::transport::{self, KEY_LEN, NOISE_MAX, Reassembler};
use serde_json::{Value, json};

/// A fixed start for the fake clock (epoch ms).
pub const T0: u64 = 1_780_000_000_000;

pub struct Key {
    pub private: [u8; KEY_LEN],
    pub public: [u8; KEY_LEN],
}

pub fn gateway_key() -> Key {
    let private = transport::generate_private_key().unwrap();
    Key {
        public: transport::public_key(&private),
        private,
    }
}

pub fn welcome() -> Value {
    json!({"t":"welcome","v":2,"host":"studio-mac","os":"macos","version":"0.1.0","device":"d3f1","permission":"operate"})
}

/// A welcome from a gateway that streams.
pub fn welcome_stream() -> Value {
    let mut w = welcome();
    w["features"] = json!(["stream"]);
    w
}

/// The gateway's side of one socket.
pub struct Gw {
    pub url: String,
    key: [u8; KEY_LEN],
    hs: Option<snow::HandshakeState>,
    noise: Option<snow::TransportState>,
    queue: Vec<Vec<u8>>,
    rx: Reassembler,
    /// Decrypted, decoded client messages.
    pub sent: Vec<Value>,
    /// Raw frames the client sent.
    pub frames: Vec<Vec<u8>>,
    pub client_hello: Option<Value>,
    pub closed: bool,
    /// What message 2 carries.
    pub hello: Value,
}

impl Gw {
    fn new(url: &str, key: [u8; KEY_LEN]) -> Gw {
        Gw {
            url: url.to_string(),
            key,
            hs: None,
            noise: None,
            queue: Vec::new(),
            rx: Reassembler::new(rift_remote::MAX_UPLOAD_MESSAGE),
            sent: Vec::new(),
            frames: Vec::new(),
            client_hello: None,
            closed: false,
            hello: json!({"v":2,"host":"studio-mac","os":"macos","version":"0.1.0"}),
        }
    }

    pub fn handshake_done(&self) -> bool {
        self.noise.is_some()
    }

    fn process(&mut self, frame: Vec<u8>) {
        self.frames.push(frame.clone());
        let mut buf = vec![0u8; NOISE_MAX];
        if let Some(noise) = self.noise.as_mut() {
            let n = noise
                .read_message(&frame, &mut buf)
                .expect("client frame decrypts");
            if let Some(msg) = self.rx.push(&buf[..n]).expect("client framing") {
                let v: Value = serde_json::from_slice(&msg).expect("client JSON");
                self.sent.push(v);
            }
            return;
        }
        let hs = self.hs.get_or_insert_with(|| {
            transport::builder()
                .local_private_key(&self.key)
                .and_then(|b| b.build_responder())
                .unwrap()
        });
        let n = hs
            .read_message(&frame, &mut buf)
            .expect("handshake message");
        if hs.is_handshake_finished() {
            self.client_hello = Some(serde_json::from_slice(&buf[..n]).expect("client hello"));
            let hs = self.hs.take().unwrap();
            self.noise = Some(hs.into_transport_mode().unwrap());
        } else {
            let body = serde_json::to_vec(&self.hello).unwrap();
            let n = hs.write_message(&body, &mut buf).unwrap();
            self.queue.push(buf[..n].to_vec());
        }
    }

    /// The frames of one JSON message, chunked and encrypted (the nonces
    /// advance: a frame not delivered is lost).
    pub fn encrypt(&mut self, msg: &[u8], chunk: usize) -> Vec<Vec<u8>> {
        let noise = self.noise.as_mut().expect("handshake done");
        let mut out = Vec::new();
        let mut parts = msg.chunks(chunk.max(1)).peekable();
        if msg.is_empty() {
            out.push(seal(noise, &[0]));
        }
        while let Some(p) = parts.next() {
            let mut plain = vec![if parts.peek().is_some() { 1 } else { 0 }];
            plain.extend_from_slice(p);
            out.push(seal(noise, &plain));
        }
        out
    }

    /// One plaintext as a transport frame (stream frames, raw chunks).
    pub fn seal_plain(&mut self, plain: &[u8]) -> Vec<u8> {
        seal(self.noise.as_mut().expect("handshake done"), plain)
    }

    /// The queued message 2 (still queued).
    pub fn queued(&self) -> Vec<Vec<u8>> {
        self.queue.clone()
    }

    /// The client messages of type `t`.
    pub fn sent_t(&self, t: &str) -> Vec<Value> {
        self.sent.iter().filter(|m| m["t"] == t).cloned().collect()
    }
}

fn seal(noise: &mut snow::TransportState, plain: &[u8]) -> Vec<u8> {
    let mut buf = vec![0u8; NOISE_MAX];
    let n = noise.write_message(plain, &mut buf).unwrap();
    buf.truncate(n);
    buf
}

#[derive(Default)]
pub struct FakeNet {
    next: SockId,
    opened: Vec<(SockId, String)>,
    out: Vec<(SockId, Vec<u8>)>,
    closed: Vec<SockId>,
}

impl Net for FakeNet {
    fn open(&mut self, url: &str) -> SockId {
        self.next += 1;
        self.opened.push((self.next, url.to_string()));
        self.next
    }
    fn send(&mut self, id: SockId, frame: Vec<u8>) {
        self.out.push((id, frame));
    }
    fn close(&mut self, id: SockId) {
        self.closed.push(id);
    }
}

/// The gateway key behind a URL.
pub type GatewayFor = Box<dyn Fn(&str) -> [u8; KEY_LEN]>;

pub struct Setup {
    pub addresses: Vec<String>,
    pub relay: Option<String>,
    pub prefer_relay: bool,
    pub retry: bool,
    pub pinned: Option<[u8; KEY_LEN]>,
    pub random: f64,
    pub pair: Option<String>,
    /// The gateway key behind each URL (default: the paired gateway).
    pub gateway_for: Option<GatewayFor>,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            addresses: vec!["127.0.0.1:7878".into()],
            relay: None,
            prefer_relay: false,
            retry: true,
            pinned: None,
            random: 0.5,
            pair: None,
            gateway_for: None,
        }
    }
}

pub struct T {
    pub client: Client,
    pub net: FakeNet,
    /// Socket `i + 1`'s gateway, in opening order.
    pub gws: Vec<Gw>,
    pub now: u64,
    pub states: Vec<ConnState>,
    /// Gateway messages the client passed up.
    pub msgs: Vec<Value>,
    pub events: Vec<Event>,
    pub gateway: Key,
    gateway_for: GatewayFor,
}

pub fn setup(s: Setup) -> T {
    let gateway = gateway_key();
    let device = transport::generate_private_key().unwrap();
    let random = s.random;
    let client = Client::new(Options {
        addresses: s.addresses,
        relay: s.relay,
        prefer_relay: s.prefer_relay,
        identity: device,
        gateway_key: s.pinned.unwrap_or(gateway.public),
        hello: HelloInfo {
            name: "Sam's iPhone".into(),
            platform: "ios".into(),
            pair: s.pair,
            started: None,
        },
        random: Box::new(move || random),
        retry: s.retry,
    })
    .expect("an address");
    let paired = gateway.private;
    T {
        client,
        net: FakeNet::default(),
        gws: Vec::new(),
        now: T0,
        states: Vec::new(),
        msgs: Vec::new(),
        events: Vec::new(),
        gateway,
        gateway_for: s.gateway_for.unwrap_or_else(|| Box::new(move |_| paired)),
    }
}

impl T {
    /// Opened sockets to gateways, events to the lists.
    pub fn sync(&mut self) {
        for (id, url) in std::mem::take(&mut self.net.opened) {
            assert_eq!(id as usize, self.gws.len() + 1);
            let key = (self.gateway_for)(&url);
            self.gws.push(Gw::new(&url, key));
        }
        for (id, frame) in std::mem::take(&mut self.net.out) {
            self.gws[id as usize - 1].process(frame);
        }
        for id in std::mem::take(&mut self.net.closed) {
            self.gws[id as usize - 1].closed = true;
        }
        for e in self.client.take_events() {
            match &e {
                Event::State(s) => self.states.push((**s).clone()),
                Event::Msg(m) => self.msgs.push(serde_json::from_str(m).unwrap()),
                _ => {}
            }
            self.events.push(e);
        }
    }

    /// The gateway key behind each URL from here on.
    pub fn set_gateway_for(&mut self, f: GatewayFor) {
        self.gateway_for = f;
    }

    pub fn last(&self) -> usize {
        self.gws.len() - 1
    }

    pub fn gw(&self, i: usize) -> &Gw {
        &self.gws[i]
    }

    pub fn last_gw(&self) -> &Gw {
        self.gws.last().expect("a socket")
    }

    pub fn state(&self) -> &ConnState {
        self.states.last().expect("a state")
    }

    fn sock(&mut self, i: usize, ev: SockEvent) {
        self.client
            .on_socket(self.now, &mut self.net, i as SockId + 1, ev);
        self.sync();
    }

    pub fn start(&mut self) {
        self.client.start(self.now, &mut self.net);
        self.sync();
    }

    pub fn open(&mut self, i: usize) {
        self.sock(i, SockEvent::Open);
    }

    /// Delivers the queued handshake replies.
    pub fn deliver(&mut self, i: usize) {
        let q = std::mem::take(&mut self.gws[i].queue);
        for f in q {
            self.sock(i, SockEvent::Binary(f));
        }
    }

    /// open + handshake.
    pub fn connect(&mut self, i: usize) {
        self.open(i);
        self.deliver(i);
        assert!(self.gws[i].handshake_done(), "handshake did not complete");
    }

    pub fn recv(&mut self, i: usize, msg: Value) {
        self.recv_chunked(i, msg, transport::MAX_CHUNK);
    }

    pub fn recv_chunked(&mut self, i: usize, msg: Value, chunk: usize) {
        let frames = self.gws[i].encrypt(msg.to_string().as_bytes(), chunk);
        for f in frames {
            self.sock(i, SockEvent::Binary(f));
        }
    }

    pub fn raw(&mut self, i: usize, frame: Vec<u8>) {
        self.sock(i, SockEvent::Binary(frame));
    }

    pub fn text_frame(&mut self, i: usize) {
        self.sock(i, SockEvent::Text);
    }

    pub fn error(&mut self, i: usize, message: Option<&str>) {
        self.sock(i, SockEvent::Error(message.map(str::to_string)));
    }

    pub fn close(&mut self, i: usize, reason: Option<&str>) {
        self.sock(i, SockEvent::Close(reason.map(str::to_string)));
    }

    /// The socket closes (unreachable, or the peer went away).
    pub fn drop_sock(&mut self, i: usize) {
        self.close(i, None);
    }

    /// One stream frame from the gateway.
    pub fn stream(&mut self, i: usize, kind: StreamKind, pane: u64, seq: u64, bytes: &[u8]) {
        let plain = stream_frame(kind, pane, seq, bytes);
        let f = self.gws[i].seal_plain(&plain);
        self.raw(i, f);
    }

    /// Fires the timers due within `ms`, in order.
    pub fn advance(&mut self, ms: u64) {
        let target = self.now + ms;
        while let Some(d) = self.client.next_deadline().filter(|d| *d <= target) {
            self.now = d.max(self.now);
            self.client.tick(self.now, &mut self.net);
            self.sync();
        }
        self.now = target;
    }

    pub fn call(&mut self, f: impl FnOnce(&mut Client, u64, &mut FakeNet)) {
        f(&mut self.client, self.now, &mut self.net);
        self.sync();
    }

    pub fn send(&mut self, json: &str) -> bool {
        let r = self.client.send(self.now, &mut self.net, json);
        self.sync();
        r
    }

    pub fn status(&self) -> &str {
        status_str(self.client.conn_state())
    }
}

pub fn status_str(s: &ConnState) -> &'static str {
    match serde_json::to_value(s.status).unwrap().as_str().unwrap() {
        "idle" => "idle",
        "connecting" => "connecting",
        "open" => "open",
        "closed" => "closed",
        "failed" => "failed",
        _ => "offline",
    }
}

/// The state as the app sees it (JSON).
pub fn js(s: &ConnState) -> Value {
    serde_json::to_value(s).unwrap()
}

/// Connected, welcomed (with `stream`), following pane 12 with a terminal
/// attached and a repaint applied at stream offset `seq`.
pub fn streaming(seq: u64) -> (T, Arc<Mutex<Pane>>) {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, Arc::clone(&sink)));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, json!({"t":"stream_start","pane":12,"seq":seq,"cols":40,"rows":5,"resume":false,"ambiguous_wide":false}));
    t.stream(0, StreamKind::Repaint, 12, 0, b"repainted\r\n");
    t.stream(0, StreamKind::Live, 12, seq, b"");
    (t, sink)
}

/// The text of a terminal's document rows.
pub fn rows(p: &Arc<Mutex<Pane>>) -> Vec<String> {
    let p = p.lock().unwrap();
    (0..p.total_rows()).map(|i| p.row_text(i)).collect()
}

/// The first row with text (the terminal's screen starts with it).
pub fn has_row(p: &Arc<Mutex<Pane>>, text: &str) -> bool {
    rows(p).iter().any(|r| r == text)
}
