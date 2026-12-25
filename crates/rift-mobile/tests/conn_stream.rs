//! The byte stream (feature `stream`, docs/remote-protocol.md): a followed
//! pane's repaint and live bytes into the attached terminal, resizes in
//! byte order, the end, resuming with `after`; and the app's
//! old `adverse.test.ts` ported to it (Noise rejects frames out of
//! sequence: nothing is applied twice or out of order, and the stream
//! resumes from what the terminal holds).

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use rift_mobile::Pane;
use rift_mobile::conn::client::*;
use rift_remote::protocol::StreamKind::{Live, Repaint};
use serde_json::json;

fn start(seq: u64, cols: u16, rows: u16, resume: bool) -> serde_json::Value {
    json!({"t":"stream_start","pane":12,"seq":seq,"cols":cols,"rows":rows,"resume":resume,"ambiguous_wide":false})
}

fn stream_msgs(t: &T, i: usize) -> Vec<serde_json::Value> {
    t.gw(i).sent_t("stream")
}

#[test]
fn start_repaint_live_bytes_resize_and_end() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    sink.lock().unwrap().feed(b"old content\r\n");
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    assert_eq!(
        stream_msgs(&t, 0),
        [json!({"t":"stream","pane":12,"after":null})]
    );

    t.recv(0, start(4096, 40, 5, false));
    t.stream(0, Repaint, 12, 0, b"\x1b[1mfirst ");
    t.stream(0, Repaint, 12, 10, b"half\x1b[m\r\nsecond\r\n");
    // a half-applied repaint is never drawn: the old terminal stays meanwhile
    assert!(has_row(&sink, "old content"));
    let before = sink.lock().unwrap().generation;
    t.stream(0, Live, 12, 4096, b"live 1\r\n");
    {
        let p = sink.lock().unwrap();
        assert_eq!(
            (p.cols(), p.screen_rows()),
            (40, 5),
            "reset to the start's size"
        );
        assert!(p.generation > before, "the view redraws");
    }
    assert!(!has_row(&sink, "old content"));
    assert!(has_row(&sink, "first half"));
    assert!(has_row(&sink, "live 1"));
    assert_eq!(t.client.following(), Some((12, Some(4096 + 8))));

    // a resize applies at its place among the bytes
    t.recv(
        0,
        json!({"t":"stream_resize","pane":12,"seq":4104,"cols":60,"rows":8}),
    );
    assert_eq!(sink.lock().unwrap().cols(), 60);
    t.stream(0, Live, 12, 4104, b"live 2\r\n");
    assert!(has_row(&sink, "live 2"));

    t.recv(0, json!({"t":"stream_end","pane":12,"reason":"gone"}));
    assert_eq!(t.client.following(), None);
    assert_eq!(
        t.msgs.last().unwrap()["t"],
        "stream_end",
        "the app hears it"
    );
    // bytes of a stream that ended go nowhere
    t.stream(0, Live, 12, 4112, b"late\r\n");
    assert!(!has_row(&sink, "late"));
}

#[test]
fn a_repaint_with_nothing_after_it_is_applied_once_it_settles() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(100, 40, 5, false));
    t.stream(0, Repaint, 12, 0, b"quiet pane\r\n");
    t.advance(REPAINT_SETTLE_MS - 1);
    assert!(!has_row(&sink, "quiet pane"));
    t.advance(1);
    assert!(has_row(&sink, "quiet pane"));
    assert_eq!(t.client.following(), Some((12, Some(100))));
}

#[test]
fn a_repaint_frame_after_the_settle_time_still_reaches_the_terminal() {
    // a slow link: the repaint shows once it settled, then its next frame
    // comes; dropping it left the phone's screen short of the desktop's
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(100, 40, 5, false));
    t.stream(0, Repaint, 12, 0, b"first half\r\n");
    t.advance(REPAINT_SETTLE_MS);
    assert!(has_row(&sink, "first half"));
    t.stream(0, Repaint, 12, 12, b"second half\r\n");
    assert!(has_row(&sink, "second half"));
    t.stream(0, Live, 12, 100, b"live\r\n");
    assert!(has_row(&sink, "live") && has_row(&sink, "first half"));
    assert_eq!(t.client.following(), Some((12, Some(106))));
    // once live bytes came, a stray repaint frame is no part of the screen
    t.stream(0, Repaint, 12, 25, b"stray\r\n");
    assert!(!has_row(&sink, "stray"));
}

#[test]
fn a_late_repaint_frame_out_of_order_asks_for_a_fresh_repaint() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(100, 40, 5, false));
    t.stream(0, Repaint, 12, 0, b"first half\r\n");
    t.advance(REPAINT_SETTLE_MS);
    let before = stream_msgs(&t, 0).len();
    t.stream(0, Repaint, 12, 40, b"a gap\r\n");
    assert!(!has_row(&sink, "a gap"));
    let asks = stream_msgs(&t, 0);
    assert_eq!(asks.len(), before + 1, "{asks:?}");
    assert_eq!(asks.last().unwrap()["after"], serde_json::Value::Null);
}

#[test]
fn a_resize_right_after_the_repaint_applies_to_it() {
    // held tall as the phone attaches: the resize comes before any live
    // byte, while the repaint is still settling
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(100, 40, 5, false));
    t.stream(0, Repaint, 12, 0, b"\x1b[?1049h\x1b[Hprogram\r\n");
    t.recv(
        0,
        json!({"t":"stream_resize","pane":12,"seq":100,"cols":40,"rows":1000}),
    );
    {
        let p = sink.lock().unwrap();
        assert_eq!((p.cols(), p.screen_rows()), (40, 1000));
    }
    assert!(has_row(&sink, "program"));
    t.stream(0, Live, 12, 100, b"live\r\n");
    assert!(has_row(&sink, "live"));
    assert_eq!(t.client.following(), Some((12, Some(106))));
}

#[test]
fn resumes_with_after_on_a_new_connection_and_keeps_the_terminal() {
    let (mut t, sink) = streaming(4096);
    t.stream(0, Live, 12, 4096, b"one\r\n");
    t.drop_sock(0);
    t.advance(backoff_delay(0, 0.5));
    t.connect(1);
    t.recv(1, welcome_stream());
    assert_eq!(
        stream_msgs(&t, 1),
        [json!({"t":"stream","pane":12,"after":4101})],
        "the pane first, resuming after what the terminal holds"
    );
    let g = sink.lock().unwrap().generation;
    t.recv(1, start(4101, 40, 5, true));
    t.stream(1, Live, 12, 4101, b"two\r\n");
    assert!(has_row(&sink, "repainted"), "kept: no repaint on a resume");
    assert!(has_row(&sink, "one"));
    assert!(has_row(&sink, "two"));
    assert!(sink.lock().unwrap().generation > g);
}

#[test]
fn a_resume_that_does_not_continue_where_the_terminal_ends_asks_for_a_fresh_repaint() {
    let (mut t, _sink) = streaming(4096);
    t.drop_sock(0);
    t.advance(backoff_delay(0, 0.5));
    t.connect(1);
    t.recv(1, welcome_stream());
    t.recv(1, start(9999, 40, 5, true));
    assert_eq!(
        stream_msgs(&t, 1).last().unwrap(),
        &json!({"t":"stream","pane":12,"after":null})
    );
}

#[test]
fn a_frame_for_a_pane_without_a_terminal_or_not_followed_is_dropped() {
    let (mut t, sink) = streaming(4096);
    // another pane's frame: not this phone's
    t.stream(0, Live, 13, 0, b"pane 13\r\n");
    assert!(!has_row(&sink, "pane 13"));
    assert_eq!(t.client.following(), Some((12, Some(4096))));
    // the followed pane with no terminal attached: nothing holds it
    t.call(|c, _, _| c.detach(12));
    t.stream(0, Live, 12, 4096, b"unattached\r\n");
    assert!(!has_row(&sink, "unattached"));
    assert_eq!(t.client.following(), Some((12, None)));
    // attaching again starts over with a fresh repaint
    let fresh = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, fresh.clone()));
    assert_eq!(
        stream_msgs(&t, 0).last().unwrap(),
        &json!({"t":"stream","pane":12,"after":null})
    );
}

#[test]
fn a_lag_restart_replaces_the_terminal_with_the_fresh_repaint() {
    let (mut t, sink) = streaming(4096);
    t.stream(0, Live, 12, 4096, b"before the lag\r\n");
    assert!(has_row(&sink, "before the lag"));
    // the phone fell behind past 1 MiB: the gateway starts over fresh
    t.recv(0, start(2_000_000, 50, 6, false));
    t.stream(0, Repaint, 12, 0, b"after the lag\r\n");
    t.stream(0, Live, 12, 2_000_000, b"live again\r\n");
    assert!(!has_row(&sink, "before the lag"));
    assert!(has_row(&sink, "after the lag"));
    assert!(has_row(&sink, "live again"));
    assert_eq!(sink.lock().unwrap().cols(), 50);
    assert_eq!(t.client.following(), Some((12, Some(2_000_012))));
}

#[test]
fn a_fresh_repaint_keeps_the_blocks_the_person_selected() {
    let list = b"$ ls\r\na  b\r\n$ git status\r\nclean\r\n$ \x1b]6974;1;0,1,2,0,3,d,ls;2,3,4,0,5,d,git%20status;4,,,,0,p,\x1b\\";
    let (mut t, sink) = streaming(4096);
    t.recv(0, start(10_000, 50, 6, false));
    t.stream(0, Repaint, 12, 0, list);
    t.stream(0, Live, 12, 10_000, b"");
    let selected = |sink: &Arc<Mutex<Pane>>| {
        let p = sink.lock().unwrap();
        p.marks
            .list
            .iter()
            .filter(|b| b.selected)
            .map(|b| b.command.clone())
            .collect::<Vec<_>>()
    };
    {
        let mut p = sink.lock().unwrap();
        let id = p.marks.list[1].id;
        p.marks.toggle(id);
    }
    assert_eq!(selected(&sink), ["git status"]);
    // the phone fell behind: the gateway starts over with a fresh repaint
    t.recv(0, start(20_000, 50, 6, false));
    t.stream(0, Repaint, 12, 0, list);
    t.stream(0, Live, 12, 20_000, b"");
    assert_eq!(t.client.following(), Some((12, Some(20_000))));
    assert_eq!(selected(&sink), ["git status"]);
    // the app shows another pane and comes back: a new view, a fresh repaint
    t.call(|c, _, _| c.detach(12));
    t.call(|c, now, net| c.follow(now, net, Some(7)));
    let back = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, Arc::clone(&back)));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(30_000, 50, 6, false));
    t.stream(0, Repaint, 12, 0, list);
    t.stream(0, Live, 12, 30_000, b"");
    assert_eq!(t.client.following(), Some((12, Some(30_000))));
    assert_eq!(selected(&back), ["git status"]);
    // once: a later repaint into a view with nothing selected keeps it so
    back.lock().unwrap().marks.unselect_all();
    t.recv(0, start(40_000, 50, 6, false));
    t.stream(0, Repaint, 12, 0, list);
    t.stream(0, Live, 12, 40_000, b"");
    assert!(selected(&back).is_empty());
}

#[test]
fn a_fresh_repaint_keeps_how_a_block_was_switched_and_moved() {
    let list = b"$ ls\r\na  b\r\n$ git status\r\nclean\r\n$ \x1b]6974;1;0,1,2,0,3,d,ls;2,3,4,0,5,d,git%20status;4,,,,0,p,\x1b\\";
    let (mut t, sink) = streaming(4096);
    let fresh = |t: &mut T, at: u64| {
        t.recv(0, start(at, 50, 6, false));
        t.stream(0, Repaint, 12, 0, list);
        t.stream(0, Live, 12, at, b"");
    };
    let state = |sink: &Arc<Mutex<Pane>>| {
        let p = sink.lock().unwrap();
        let of = |b: &rift_mobile::blocks::Block| (b.wrap, b.side);
        p.marks.list.iter().map(of).collect::<Vec<_>>()
    };
    fresh(&mut t, 10_000);
    {
        let mut p = sink.lock().unwrap();
        p.marks.ask(2);
        let ids: Vec<u64> = p.marks.list.iter().map(|b| b.id).collect();
        p.marks.set_wrap(ids[0], true);
        p.marks.set_wrap(ids[1], false);
        p.marks.set_side(ids[1], 12.5);
    }
    let kept = [(Some(true), 0.0), (Some(false), 12.5), (None, 0.0)];
    fresh(&mut t, 20_000);
    assert_eq!(state(&sink), kept);
    // another pane and back: a new view, told the same choice for all
    t.call(|c, _, _| c.detach(12));
    t.call(|c, now, net| c.follow(now, net, Some(7)));
    let back = Arc::new(Mutex::new(Pane::new(80, 24)));
    back.lock().unwrap().marks.ask(2);
    t.call(|c, now, net| c.attach(now, net, 12, Arc::clone(&back)));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    fresh(&mut t, 30_000);
    assert_eq!(state(&back), kept);
    // a choice for all made meanwhile ends them
    t.call(|c, _, _| c.detach(12));
    t.call(|c, now, net| c.follow(now, net, Some(7)));
    let back = Arc::new(Mutex::new(Pane::new(80, 24)));
    back.lock().unwrap().marks.ask(3);
    t.call(|c, now, net| c.attach(now, net, 12, Arc::clone(&back)));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    fresh(&mut t, 40_000);
    assert_eq!(state(&back), [(None, 0.0); 3]);
}

#[test]
fn bytes_already_held_are_skipped_and_missing_bytes_ask_for_a_fresh_repaint() {
    let (mut t, sink) = streaming(100);
    t.stream(0, Live, 12, 100, b"abc");
    // overlapping: only the part after what is held
    t.stream(0, Live, 12, 101, b"bcdef\r\n");
    assert!(has_row(&sink, "abcdef"), "{:?}", rows(&sink));
    assert_eq!(t.client.following(), Some((12, Some(108))));
    // a gap
    t.stream(0, Live, 12, 200, b"gap");
    assert_eq!(
        stream_msgs(&t, 0).last().unwrap(),
        &json!({"t":"stream","pane":12,"after":null})
    );
    assert_eq!(t.client.following(), Some((12, None)));
}

#[test]
fn a_repaint_frame_out_of_order_asks_for_a_fresh_repaint() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(10, 40, 5, false));
    t.stream(0, Repaint, 12, 5, b"skipped ahead");
    assert_eq!(stream_msgs(&t, 0).len(), 2);
    assert_eq!(t.client.following(), Some((12, None)));
}

#[test]
fn a_gateway_without_stream_is_told_to_the_app_and_never_asked() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome());
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    assert!(stream_msgs(&t, 0).is_empty());
    assert!(t.events.contains(&Event::StreamUnsupported));
}

#[test]
fn following_another_pane_or_none_tells_the_gateway() {
    let (mut t, _sink) = streaming(4096);
    t.call(|c, now, net| c.follow(now, net, Some(13)));
    assert_eq!(
        stream_msgs(&t, 0).last().unwrap(),
        &json!({"t":"stream","pane":13,"after":null})
    );
    // `stopped` for the replaced stream leaves the new one followed
    t.recv(0, json!({"t":"stream_end","pane":12,"reason":"stopped"}));
    assert_eq!(t.client.following(), Some((13, None)));
    t.call(|c, now, net| c.follow(now, net, None));
    assert_eq!(
        stream_msgs(&t, 0).last().unwrap(),
        &json!({"t":"stream","pane":null,"after":null})
    );
    assert_eq!(t.client.following(), None);
}

#[test]
fn a_denied_stream_stops_following() {
    let (mut t, _sink) = streaming(4096);
    t.recv(0, json!({"t":"stream_end","pane":12,"reason":"denied"}));
    assert_eq!(t.client.following(), None);
}

#[test]
fn a_repaint_cut_off_by_a_dropped_connection_is_not_resumed() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(10, 40, 5, false));
    t.stream(0, Repaint, 12, 0, b"half a rep");
    t.drop_sock(0);
    t.advance(backoff_delay(0, 0.5));
    t.connect(1);
    t.recv(1, welcome_stream());
    assert_eq!(
        stream_msgs(&t, 1),
        [json!({"t":"stream","pane":12,"after":null})]
    );
}

#[test]
fn the_wire_fixtures_parse_as_the_core_reads_them() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../rift-remote/fixtures/");
    let read = |f: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}{f}")).unwrap()).unwrap()
    };
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    assert_eq!(stream_msgs(&t, 0)[0], read("client/stream.json"));
    t.recv(0, read("server/stream-start.json"));
    t.stream(0, Repaint, 12, 0, b"x");
    t.stream(0, Live, 12, 4096, &vec![b'.'; 6000 - 4096]);
    t.recv(0, read("server/stream-resize.json"));
    assert_eq!(sink.lock().unwrap().cols(), 100);
    t.call(|c, now, net| c.follow(now, net, None));
    assert_eq!(
        stream_msgs(&t, 0).last().unwrap(),
        &read("client/stream-stop.json")
    );
}

// --- adverse networks (adverse.test.ts) ------------------------------------------

/// Reconnects after the backoff and checks the stream resumes from `after`.
fn expect_resume(t: &mut T, after: Option<u64>) {
    let before = t.gws.len();
    t.advance(backoff_delay(0, 0.5));
    assert_eq!(t.gws.len(), before + 1);
    let i = t.last();
    t.connect(i);
    t.recv(i, welcome_stream());
    assert_eq!(
        stream_msgs(t, i)[0],
        json!({"t":"stream","pane":12,"after":after})
    );
}

fn live_frame(t: &mut T, seq: u64, bytes: &[u8]) -> Vec<u8> {
    let plain = rift_remote::protocol::stream_frame(Live, 12, seq, bytes);
    t.gws[0].seal_plain(&plain)
}

#[test]
fn a_duplicated_frame_closes_the_socket_nothing_is_applied_twice_resumes_with_after() {
    let (mut t, sink) = streaming(100);
    let f = live_frame(&mut t, 100, b"once\r\n");
    t.raw(0, f.clone());
    t.raw(0, f); // replayed by the network
    assert_eq!(rows(&sink).iter().filter(|r| *r == "once").count(), 1);
    assert!(t.gw(0).closed);
    let s = js(t.client.conn_state());
    assert_eq!(
        (s["status"].clone(), s["error"].clone()),
        (json!("closed"), json!("decryption failed"))
    );
    expect_resume(&mut t, Some(106));
}

#[test]
fn reordered_frames_close_the_socket_before_anything_out_of_order_is_applied() {
    let (mut t, sink) = streaming(100);
    let f1 = live_frame(&mut t, 100, b"first\r\n");
    let f2 = live_frame(&mut t, 107, b"second\r\n");
    t.raw(0, f2);
    t.raw(0, f1); // the old socket is gone: ignored
    assert!(!has_row(&sink, "first") && !has_row(&sink, "second"));
    assert!(t.gw(0).closed);
    expect_resume(&mut t, Some(100));
}

#[test]
fn a_dropped_frame_makes_the_next_one_fail_resumes_from_the_last_applied_offset() {
    let (mut t, sink) = streaming(100);
    let f1 = live_frame(&mut t, 100, b"first\r\n");
    t.raw(0, f1);
    let _lost = live_frame(&mut t, 107, b"lost\r\n");
    let f3 = live_frame(&mut t, 113, b"third\r\n");
    t.raw(0, f3);
    assert!(has_row(&sink, "first"));
    assert!(!has_row(&sink, "third"));
    assert!(t.gw(0).closed);
    expect_resume(&mut t, Some(107));
}

#[test]
fn a_reordered_chunk_inside_one_message_is_rejected_the_same_way() {
    let (mut t, _sink) = streaming(100);
    let n = t.msgs.len();
    let big = json!({"t":"output","id":"o1","pane":12,"block":1,"from":0,"text":"x".repeat(130_000),"total":1});
    let frames = t.gws[0].encrypt(
        big.to_string().as_bytes(),
        rift_remote::transport::MAX_CHUNK,
    );
    assert!(frames.len() >= 3);
    t.raw(0, frames[1].clone());
    assert_eq!(t.msgs.len(), n);
    assert!(t.gw(0).closed);
}

#[test]
fn delayed_frames_that_keep_their_order_are_applied_in_order() {
    let (mut t, sink) = streaming(100);
    let frames: Vec<Vec<u8>> = [b"a\r\n", b"b\r\n", b"c\r\n"]
        .iter()
        .enumerate()
        .map(|(i, b)| live_frame(&mut t, 100 + 3 * i as u64, *b))
        .collect();
    for f in frames {
        t.advance(1_000);
        t.raw(0, f);
    }
    let r = rows(&sink);
    let at = |s: &str| r.iter().position(|x| x == s).unwrap();
    assert!(at("a") < at("b") && at("b") < at("c"));
    assert_eq!(t.status(), "open");
}

#[test]
fn frames_delayed_past_the_idle_limit_the_client_gives_up_and_resumes_on_a_new_socket() {
    let (mut t, sink) = streaming(100);
    let late = live_frame(&mut t, 100, b"late\r\n");
    t.advance(IDLE_TIMEOUT_MS);
    assert!(t.gw(0).closed);
    t.advance(backoff_delay(0, 0.5));
    assert_eq!(t.gws.len(), 2);
    t.connect(1);
    t.advance(5_000);
    t.raw(0, late); // the late frame lands on the dead socket: ignored
    assert!(!has_row(&sink, "late"));
    t.recv(1, welcome_stream());
    assert_eq!(
        stream_msgs(&t, 1)[0],
        json!({"t":"stream","pane":12,"after":100})
    );
}

#[test]
fn a_frame_from_the_previous_session_replayed_into_the_new_one_is_rejected() {
    let (mut t, sink) = streaming(100);
    let old = live_frame(&mut t, 100, b"old session\r\n");
    t.drop_sock(0);
    t.advance(backoff_delay(0, 0.5));
    t.connect(1);
    t.recv(1, welcome_stream());
    t.raw(1, old); // other session keys: fails to authenticate
    assert!(!has_row(&sink, "old session"));
    assert!(t.gw(1).closed);
}

#[test]
fn a_duplicated_handshake_message_2_is_rejected_and_the_attempt_dropped() {
    let mut t = setup(Setup::default());
    t.start();
    t.open(0);
    let msg2 = t.gw(0).queued()[0].clone();
    t.deliver(0);
    assert!(t.gw(0).handshake_done());
    t.raw(0, msg2); // replayed message 2 arrives as a transport frame: fails to decrypt
    assert!(t.gw(0).closed);
    assert_eq!(t.status(), "closed");
}

#[test]
fn an_endless_chunk_stream_is_cut_at_1_mib_not_buffered() {
    let (mut t, _sink) = streaming(100);
    let mut chunk = vec![0u8; 1 + rift_remote::transport::MAX_CHUNK];
    chunk[0] = 0x01;
    let limit = rift_remote::MAX_GATEWAY_MESSAGE.div_ceil(rift_remote::transport::MAX_CHUNK);
    let mut sent = 0;
    while !t.gw(0).closed && sent < limit + 5 {
        let f = t.gws[0].seal_plain(&chunk);
        t.raw(0, f);
        sent += 1;
    }
    assert!(t.gw(0).closed);
    assert_eq!(sent, limit);
    assert_eq!(js(t.client.conn_state())["error"], "message too large");
}

#[test]
fn backoff_stays_at_or_under_the_cap_and_the_client_gives_up_after_max_retries_lan_and_relay() {
    let mut t = setup(Setup {
        addresses: vec!["192.168.1.29:7878".into(), "10.0.0.5:7878".into()],
        relay: Some("wss://relay.example.com".into()),
        random: 1.0,
        ..Setup::default()
    });
    t.start();
    let mut delays = Vec::new();
    for round in 0..MAX_RETRIES {
        for _ in 0..3 {
            let i = t.last();
            t.drop_sock(i);
        }
        let s = t.client.conn_state().clone();
        assert_eq!(status_str(&s), "closed");
        assert_eq!(s.attempt, round);
        delays.push(s.retry_in_ms.unwrap());
        t.advance(s.retry_in_ms.unwrap());
    }
    assert!(delays.iter().all(|&d| d <= BACKOFF_CAP_MS));
    assert_eq!(
        delays,
        (0..5).map(|n| backoff_delay(n, 1.0)).collect::<Vec<_>>()
    );
    // the round after the last retry ends the client: nothing is scheduled
    for _ in 0..3 {
        let i = t.last();
        t.drop_sock(i);
    }
    let s = js(t.client.conn_state());
    assert_eq!(s["failure"], "gave_up");
    assert_eq!(
        (s["retryInMs"].clone(), s["retryAt"].clone()),
        (json!(null), json!(null))
    );
    // Three paths per round, one socket each, the first round and each retry.
    assert_eq!(t.gws.len(), (MAX_RETRIES as usize + 1) * 3);
    t.advance(60_000);
    assert_eq!(t.gws.len(), (MAX_RETRIES as usize + 1) * 3);
}

#[test]
fn a_stalled_handshake_on_every_lan_address_hands_over_to_the_relay_at_the_deadline() {
    let mut t = setup(Setup {
        addresses: vec!["192.168.1.29:7878".into(), "10.0.0.5:7878".into()],
        relay: Some("wss://relay.example.com".into()),
        ..Setup::default()
    });
    t.start();
    t.open(0);
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS);
    t.open(1);
    t.advance(LAN_HANDSHAKE_TIMEOUT_MS);
    assert_eq!(
        t.last_gw().url,
        format!(
            "wss://relay.example.com/connect?id={}",
            rift_remote::registry::routing_id(&t.gateway.public)
        )
    );
    assert_eq!(js(t.client.conn_state())["path"]["kind"], "relay");
    // The relay stalls too: its own deadline, then a backoff round.
    t.open(2);
    t.advance(RELAY_HANDSHAKE_TIMEOUT_MS);
    let s = js(t.client.conn_state());
    assert_eq!(
        (s["status"].clone(), s["error"].clone()),
        (json!("closed"), json!(NO_ANSWER))
    );
}

#[test]
fn a_stream_start_from_a_desktop_without_ambiguous_wide_starts_narrow() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(
        0,
        json!({"t":"stream_start","pane":12,"seq":10,"cols":40,"rows":5,"resume":false}),
    );
    t.stream(0, Repaint, 12, 0, b"older desktop\r\n");
    t.stream(0, Live, 12, 10, b"live\r\n");
    assert!(has_row(&sink, "older desktop"));
    assert!(has_row(&sink, "live"));
    assert_eq!(t.client.following(), Some((12, Some(16))));
}

fn echoes(t: &T) -> Vec<(&'static str, u64)> {
    t.events
        .iter()
        .filter_map(|e| match e {
            Event::Echo { what, ms } => Some((*what, *ms)),
            _ => None,
        })
        .collect()
}

#[test]
fn typing_and_scrolling_to_screen_are_timed_to_the_next_stream_bytes() {
    let (mut t, _sink) = streaming(4096);
    let key = |id: &str| format!(r#"{{"t":"keys","id":"{id}","pane":12,"keys":["a"]}}"#);
    t.advance(2_000);
    assert!(t.send(&key("k1")));
    t.advance(37);
    t.stream(0, Live, 12, 4096, b"a");
    assert_eq!(echoes(&t), [("input", 37)]);

    // within a second of the last input the clock does not start: the next
    // bytes may answer the earlier one
    t.advance(100);
    assert!(t.send(&key("k2")));
    t.advance(20);
    t.stream(0, Live, 12, 4097, b"a");
    assert_eq!(echoes(&t).len(), 1);

    // a scroll after a quiet second is timed as Scrolling to screen
    t.advance(1_500);
    assert!(t.send(r#"{"t":"scroll","id":"s1","pane":12,"lines":-3}"#));
    t.advance(52);
    t.stream(0, Live, 12, 4098, b"x");
    assert_eq!(echoes(&t)[1], ("scroll", 52));

    // an input nothing answers within the window is dropped, never late
    t.advance(1_500);
    assert!(t.send(&key("k3")));
    t.advance(ECHO_WINDOW_MS + 1);
    t.stream(0, Live, 12, 4099, b"y");
    assert_eq!(echoes(&t).len(), 2);

    // what is not input (a subscribe, a fit) starts no clock
    t.advance(1_500);
    assert!(t.send(r#"{"t":"fit","id":"f1","pane":12,"cols":40,"rows":5}"#));
    t.advance(10);
    t.stream(0, Live, 12, 4100, b"z");
    assert_eq!(echoes(&t).len(), 2);
    assert_eq!(
        Event::Echo {
            what: "input",
            ms: 37
        }
        .to_json(&Extras::default()),
        r#"{"e":"echo","ms":37,"what":"input"}"#
    );
}

fn talls(t: &T) -> Vec<(u64, bool)> {
    t.gw(0)
        .sent_t("tall")
        .iter()
        .map(|m| (m["pane"].as_u64().unwrap(), m["on"].as_bool().unwrap()))
        .collect()
}

#[test]
fn a_full_screen_program_is_held_tall_renewed_and_given_back() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    let mut w = welcome_stream();
    w["features"] = json!(["stream", "tall"]);
    t.recv(0, w);
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    // the app classes the pane's program as one to hold (an agent, a pager)
    t.call(|c, now, net| c.set_tall_ok(now, net, Some(12)));
    t.recv(0, start(0, 40, 5, false));
    t.stream(0, Live, 12, 0, b"$ ");
    assert!(talls(&t).is_empty(), "a shell is not held");

    // the program enters the alternate screen: held, then renewed
    t.stream(0, Live, 12, 2, b"\x1b[?1049h");
    assert_eq!(talls(&t), [(12, true)]);
    t.stream(0, Live, 12, 10, b"x");
    assert_eq!(talls(&t).len(), 1, "not again before the renewal");
    t.advance(TALL_RENEW_MS);
    assert_eq!(talls(&t), [(12, true), (12, true)]);

    // it leaves: given back once
    t.stream(0, Live, 12, 11, b"\x1b[?1049l");
    assert_eq!(talls(&t).last(), Some(&(12, false)));
    let n = talls(&t).len();
    t.advance(TALL_RENEW_MS * 3);
    t.stream(0, Live, 12, 19, b"y");
    assert_eq!(talls(&t).len(), n, "nothing more once given back");

    // held again, then the phone follows nothing: given back
    t.stream(0, Live, 12, 20, b"\x1b[?1049h");
    assert_eq!(talls(&t).last(), Some(&(12, true)));
    t.call(|c, now, net| c.follow(now, net, None));
    assert_eq!(talls(&t).last(), Some(&(12, false)));
}

#[test]
fn a_gateway_without_tall_is_never_asked() {
    let (mut t, _sink) = streaming(4096);
    t.call(|c, now, net| c.set_tall_ok(now, net, Some(12)));
    t.stream(0, Live, 12, 4096, b"\x1b[?1049h");
    t.advance(TALL_RENEW_MS * 2);
    assert!(talls(&t).is_empty());
}

/// Held tall only a program the app classes as drawing a document to
/// scroll (a coding agent, a pager): an editor or a program with a bottom
/// bar (vim, htop) gets the phone's rows, or its last line would sit on
/// row 1000, out of view.
#[test]
fn only_a_program_the_app_allows_is_held_tall() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    let mut w = welcome_stream();
    w["features"] = json!(["stream", "tall"]);
    t.recv(0, w);
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(0, 40, 5, false));

    // vim: not allowed, never held, not on renewal either
    t.stream(0, Live, 12, 0, b"\x1b[?1049h");
    t.advance(TALL_RENEW_MS * 2);
    t.stream(0, Live, 12, 8, b"x");
    assert!(talls(&t).is_empty(), "vim is not held");

    // the pane's program is now an agent: held at once
    t.call(|c, now, net| c.set_tall_ok(now, net, Some(12)));
    assert_eq!(talls(&t), [(12, true)]);

    // the app allows another pane only (vim again here): given back at once
    t.call(|c, now, net| c.set_tall_ok(now, net, Some(13)));
    assert_eq!(talls(&t), [(12, true), (12, false)]);
    t.advance(TALL_RENEW_MS * 2);
    t.stream(0, Live, 12, 9, b"y");
    assert_eq!(talls(&t).len(), 2, "not asked again while not allowed");

    // a pager: held; then none allowed: given back
    t.call(|c, now, net| c.set_tall_ok(now, net, Some(12)));
    assert_eq!(talls(&t).last(), Some(&(12, true)));
    t.call(|c, now, net| c.set_tall_ok(now, net, None));
    assert_eq!(talls(&t).last(), Some(&(12, false)));

    // allowed before the program enters the alternate screen: held then
    t.stream(0, Live, 12, 10, b"\x1b[?1049l");
    t.call(|c, now, net| c.set_tall_ok(now, net, Some(12)));
    let n = talls(&t).len();
    t.stream(0, Live, 12, 18, b"\x1b[?1049h");
    assert_eq!(talls(&t).len(), n + 1);
    assert_eq!(talls(&t).last(), Some(&(12, true)));
}

fn pongs(t: &T) -> Vec<u64> {
    t.events
        .iter()
        .filter_map(|e| match e {
            Event::Pong { ms } => Some(*ms),
            _ => None,
        })
        .collect()
}

fn traffic(t: &T) -> Vec<(u64, u64, u64, u64)> {
    let mut at = Vec::new();
    for e in &t.events {
        if let Event::Traffic {
            bytes_in,
            bytes_out,
            frames,
        } = e
        {
            at.push((t.now, *bytes_in, *bytes_out, *frames));
        }
    }
    at
}

#[test]
fn every_pong_is_a_sample_even_when_the_round_trip_is_unchanged() {
    let (mut t, _sink) = streaming(4096);
    let answer = |t: &mut T| {
        let n = t.gw(0).sent_t("ping").last().unwrap()["n"]
            .as_u64()
            .unwrap();
        t.advance(7);
        t.recv(0, json!({"t":"pong","n":n}));
    };
    answer(&mut t);
    // to the moment the next keep-alive goes
    let sent = t.gw(0).sent_t("ping").len();
    for _ in 0..PING_INTERVAL_MS {
        t.advance(1);
        if t.gw(0).sent_t("ping").len() > sent {
            break;
        }
    }
    answer(&mut t);
    assert_eq!(pongs(&t), [7, 7]);
    assert_eq!(
        Event::Pong { ms: 7 }.to_json(&Extras::default()),
        r#"{"e":"pong","ms":7}"#
    );
}

#[test]
fn traffic_since_the_welcome_is_reported_at_most_once_a_second() {
    let (mut t, _sink) = streaming(4096);
    t.events.clear();
    t.advance(1);
    let first = traffic(&t);
    assert_eq!(first.len(), 1, "{first:?}");
    let (at, bytes_in, bytes_out, frames) = first[0];
    // the repaint and the live start of the followed pane
    assert_eq!(frames, 2);
    assert!(bytes_in > 0 && bytes_out > 0, "{first:?}");

    // a burst: reported once, a second after the last report
    for seq in 4096..4106 {
        t.stream(0, Live, 12, seq, b"a");
        t.advance(50);
    }
    // a pane this phone does not follow is not its traffic
    t.stream(0, Live, 13, 0, b"b");
    t.advance(2_000);
    let all = traffic(&t);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[1].0 >= at + TRAFFIC_EVERY_MS, "{all:?}");
    assert_eq!(all[1].3, 12);
    assert!(all[1].1 > bytes_in, "{all:?}");

    // nothing moved: nothing reported
    t.advance(5_000);
    assert_eq!(traffic(&t).len(), 2);
    assert_eq!(
        Event::Traffic {
            bytes_in: 3,
            bytes_out: 4,
            frames: 5
        }
        .to_json(&Extras::default()),
        r#"{"e":"traffic","frames":5,"in":3,"out":4}"#
    );
}

#[test]
fn a_size_past_the_phones_bounds_is_clamped_never_allocated() {
    // a broken or hostile gateway's stream_start / stream_resize: the
    // terminal stays within STREAM_MAX_COLS × STREAM_MAX_ROWS
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    t.recv(0, welcome_stream());
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(100, u16::MAX, u16::MAX, false));
    t.stream(0, Live, 12, 100, b"x");
    let max = (
        rift_remote::STREAM_MAX_COLS as usize,
        rift_remote::STREAM_MAX_ROWS as usize,
    );
    {
        let p = sink.lock().unwrap();
        assert_eq!((p.cols(), p.screen_rows()), max);
    }
    t.recv(
        0,
        json!({"t":"stream_resize","pane":12,"seq":101,"cols":10,"rows":10}),
    );
    t.recv(
        0,
        json!({"t":"stream_resize","pane":12,"seq":101,"cols":u16::MAX,"rows":u16::MAX}),
    );
    let p = sink.lock().unwrap();
    assert_eq!((p.cols(), p.screen_rows()), max);
}

#[test]
fn a_frame_whose_offset_runs_past_u64_asks_for_a_fresh_repaint() {
    let (mut t, sink) = streaming(100);
    let sent = stream_msgs(&t, 0).len();
    t.stream(0, Live, 12, u64::MAX - 2, b"0123456789");
    assert!(!has_row(&sink, "0123456789"));
    assert_eq!(t.client.following(), Some((12, None)));
    assert_eq!(stream_msgs(&t, 0).len(), sent + 1);
    // a repaint frame whose offset runs past u64 too
    t.recv(0, start(200, 40, 5, false));
    t.stream(0, Repaint, 12, 0, b"ok\r\n");
    t.stream(0, Repaint, 12, u64::MAX - 1, b"0123456789");
    assert_eq!(stream_msgs(&t, 0).len(), sent + 2);
}

#[test]
fn stream_requests_wait_within_the_gateways_rate_and_the_last_one_wins() {
    // the gateway refuses past STREAM_RATE a second (`error` `rate`), and a
    // refused request would leave the phone following nothing: the phone
    // holds back the one too many and sends what it follows by then
    let (mut t, _sink) = streaming(100);
    t.advance(rift_remote::STREAM_RATE_WINDOW.as_millis() as u64);
    let before = stream_msgs(&t, 0).len();
    for pane in [13, 14, 15, 16, 17, 18] {
        t.call(|c, now, net| c.follow(now, net, Some(pane)));
    }
    let sent = stream_msgs(&t, 0);
    assert_eq!(sent.len() - before, rift_remote::STREAM_RATE);
    assert_eq!(sent.last().unwrap()["pane"], 16);
    t.advance(rift_remote::STREAM_RATE_WINDOW.as_millis() as u64 - 1);
    assert_eq!(stream_msgs(&t, 0).len() - before, rift_remote::STREAM_RATE);
    t.advance(1);
    let sent = stream_msgs(&t, 0);
    assert_eq!(sent.len() - before, rift_remote::STREAM_RATE + 1);
    assert_eq!(
        sent.last().unwrap(),
        &json!({"t":"stream","pane":18,"after":null}),
        "the pane followed by then"
    );
    // a stop that had to wait goes out too
    for pane in [19, 20, 21] {
        t.call(|c, now, net| c.follow(now, net, Some(pane)));
    }
    t.call(|c, now, net| c.follow(now, net, None));
    t.advance(rift_remote::STREAM_RATE_WINDOW.as_millis() as u64);
    assert_eq!(
        stream_msgs(&t, 0).last().unwrap(),
        &json!({"t":"stream","pane":null,"after":null})
    );
}

#[test]
fn a_view_device_never_asks_to_hold_a_program_tall() {
    // `tall` is operate-only: the gateway refuses a view device's every
    // renewal, so it never asks
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    let mut w = welcome_stream();
    w["features"] = json!(["stream", "tall"]);
    w["permission"] = json!("view");
    t.recv(0, w);
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.call(|c, now, net| c.set_tall_ok(now, net, Some(12)));
    t.recv(0, start(0, 40, 5, false));
    t.stream(0, Live, 12, 0, b"\x1b[?1049h");
    t.advance(TALL_RENEW_MS * 2);
    assert!(sink.lock().unwrap().alt_screen());
    assert!(talls(&t).is_empty());
}

/// A fresh start's `scrollback`: the phone's terminal keeps as many history
/// rows as the desktop's pane; without it (an older desktop), its most.
#[test]
fn a_fresh_start_keeps_the_desktops_scrollback() {
    for (scrollback, kept) in [(Some(3u32), 3usize), (None, 16)] {
        let mut t = setup(Setup::default());
        t.start();
        t.connect(0);
        t.recv(0, welcome_stream());
        let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
        t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
        t.call(|c, now, net| c.follow(now, net, Some(12)));
        let mut msg = json!({"t":"stream_start","pane":12,"seq":0,"cols":40,"rows":5,
            "resume":false,"ambiguous_wide":false});
        if let Some(s) = scrollback {
            msg["scrollback"] = s.into();
        }
        t.recv(0, msg);
        t.stream(0, Repaint, 12, 0, b"\x1b[H");
        let mut lines = Vec::new();
        for i in 0..20 {
            lines.extend_from_slice(format!("line {i}\r\n").as_bytes());
        }
        t.stream(0, Live, 12, 0, &lines);
        assert_eq!(sink.lock().unwrap().history_rows(), kept, "{scrollback:?}");
    }
}

/// Following pane 12 on a desktop that says who has its full-screen program
/// (feature `owner`), with a program of 40 x 5 this phone has.
fn owning() -> (T, Arc<Mutex<Pane>>) {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    let mut w = welcome_stream();
    w["features"] = json!(["stream", "tall", "owner"]);
    t.recv(0, w);
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(0, 40, 5, false));
    t.recv(0, json!({"t":"owner","pane":12,"yours":true,"none":true}));
    t.recv(0, json!({"t":"owner","pane":12,"yours":true}));
    t.stream(0, Live, 12, 0, b"\x1b[?1049h\x1b[Hmine");
    assert!(has_row(&sink, "mine"));
    (t, sink)
}

fn size(p: &Arc<Mutex<Pane>>) -> (usize, usize) {
    let p = p.lock().unwrap();
    (p.cols(), p.screen_rows())
}

fn resized(t: &mut T, i: usize, seq: u64, cols: u16, rows: u16) {
    t.recv(
        i,
        json!({"t":"stream_resize","pane":12,"seq":seq,"cols":cols,"rows":rows}),
    );
}

/// The computer uses the program: it takes the computer's size, and the
/// phone keeps its last picture while the stream feeds the terminal beside
/// it; taken back, that terminal shows once it has the phone's size.
#[test]
fn a_program_in_use_on_the_computer_keeps_the_phones_last_picture() {
    let (mut t, sink) = owning();
    let g = sink.lock().unwrap().generation;
    t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
    assert_eq!(t.msgs.last().unwrap()["t"], "owner", "the app hears it");
    assert!(sink.lock().unwrap().generation > g);
    resized(&mut t, 0, 15, 100, 30);
    t.stream(0, Live, 12, 15, b"\x1b[2J\x1b[Htheirs");
    assert_eq!(size(&sink), (40, 5), "the picture keeps its size");
    assert!(has_row(&sink, "mine") && !has_row(&sink, "theirs"));
    assert!(sink.lock().unwrap().alt_screen());
    assert_eq!(t.client.following(), Some((12, Some(28))), "it is fed on");

    // taken back: the picture stays until the program drew at the phone's size
    let g = sink.lock().unwrap().generation;
    t.recv(0, json!({"t":"owner","pane":12,"yours":true}));
    assert!(has_row(&sink, "mine"));
    resized(&mut t, 0, 28, 40, 5);
    t.stream(0, Live, 12, 28, b"\x1b[2J\x1b[Hback");
    t.advance(REDRAW_MS - 1);
    assert!(has_row(&sink, "mine"));
    t.advance(1);
    assert!(has_row(&sink, "back") && !has_row(&sink, "mine"));
    assert_eq!(size(&sink), (40, 5));
    assert!(sink.lock().unwrap().generation > g, "the view redraws");
    // and it is the one fed from here
    t.stream(0, Live, 12, 39, b" again");
    assert!(has_row(&sink, "back again"));
}

#[test]
fn a_program_taken_back_with_no_new_size_shows_at_the_latest() {
    let (mut t, sink) = owning();
    t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
    t.stream(0, Live, 12, 15, b"\x1b[2J\x1b[Htheirs");
    t.recv(0, json!({"t":"owner","pane":12,"yours":true}));
    t.advance(TAKEN_MS - 1);
    assert!(has_row(&sink, "mine"));
    t.advance(1);
    assert!(has_row(&sink, "theirs"));
}

#[test]
fn the_program_gone_shows_the_shell_at_once() {
    let (mut t, sink) = owning();
    t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
    t.stream(0, Live, 12, 15, b"\x1b[?1049l$ ");
    assert!(has_row(&sink, "mine"));
    t.recv(0, json!({"t":"owner","pane":12,"yours":true,"none":true}));
    assert!(!sink.lock().unwrap().alt_screen());
    assert!(has_row(&sink, "$"));
}

/// With no picture from before (the pane was opened while the computer has
/// the program), its own screen shows, as it changes.
#[test]
fn without_an_earlier_picture_the_computers_screen_shows() {
    let mut t = setup(Setup::default());
    t.start();
    t.connect(0);
    let mut w = welcome_stream();
    w["features"] = json!(["stream", "tall", "owner"]);
    t.recv(0, w);
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.call(|c, now, net| c.follow(now, net, Some(12)));
    t.recv(0, start(0, 100, 30, false));
    t.stream(0, Repaint, 12, 0, b"\x1b[?1049h\x1b[Htheirs");
    t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
    t.stream(0, Live, 12, 0, b" now");
    assert!(has_row(&sink, "theirs now"));
    assert_eq!(size(&sink), (100, 30));
}

/// Held tall, and the computer takes the program before it drew at that size:
/// a thousand empty rows are no picture, the computer's screen shows.
#[test]
fn a_program_taken_before_it_drew_at_its_new_size_leaves_no_picture() {
    let (mut t, sink) = owning();
    resized(&mut t, 0, 15, 40, 1000);
    t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
    resized(&mut t, 0, 15, 100, 30);
    t.stream(0, Live, 12, 15, b"\x1b[2J\x1b[Htheirs");
    assert_eq!(size(&sink), (100, 30));
    assert!(has_row(&sink, "theirs"));
}

/// The connection drops while the picture shows, or before the computer took
/// the program: the fresh repaint goes beside the picture.
#[test]
fn the_picture_stays_over_a_new_connection() {
    for before in [true, false] {
        let (mut t, sink) = owning();
        if before {
            t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
        }
        t.drop_sock(0);
        t.advance(backoff_delay(0, 0.5));
        t.connect(1);
        let mut w = welcome_stream();
        w["features"] = json!(["stream", "tall", "owner"]);
        t.recv(1, w);
        t.recv(1, start(900, 100, 30, false));
        t.stream(1, Repaint, 12, 0, b"\x1b[?1049h\x1b[Htheirs");
        t.recv(1, json!({"t":"owner","pane":12,"yours":false}));
        t.stream(1, Live, 12, 900, b" now");
        assert_eq!(
            (rows(&sink)[0].as_str(), size(&sink)),
            ("mine", (40, 5)),
            "{before}"
        );
        t.recv(1, json!({"t":"owner","pane":12,"yours":true}));
        t.advance(TAKEN_MS);
        assert!(has_row(&sink, "theirs now"), "{before}");
    }
}

#[test]
fn a_new_view_starts_without_the_old_ones_picture() {
    let (mut t, _old) = owning();
    t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
    let sink = Arc::new(Mutex::new(Pane::new(80, 24)));
    t.call(|c, now, net| c.attach(now, net, 12, sink.clone()));
    t.recv(0, start(900, 100, 30, false));
    t.stream(0, Repaint, 12, 0, b"\x1b[?1049h\x1b[Htheirs");
    t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
    t.stream(0, Live, 12, 900, b" now");
    assert!(has_row(&sink, "theirs now"));
}

/// Only the phone that has the program holds it tall.
#[test]
fn a_program_in_use_elsewhere_is_not_held_tall() {
    let (mut t, _sink) = owning();
    t.call(|c, now, net| c.set_tall_ok(now, net, Some(12)));
    assert_eq!(talls(&t), [(12, true)]);
    t.recv(0, json!({"t":"owner","pane":12,"yours":false}));
    assert_eq!(talls(&t), [(12, true), (12, false)]);
    t.advance(TALL_RENEW_MS * 2);
    assert_eq!(talls(&t).len(), 2);
    t.recv(0, json!({"t":"owner","pane":12,"yours":true}));
    assert_eq!(talls(&t).last(), Some(&(12, true)));
}

/// The picture is the program's: its colours, its hidden cursor, what was
/// selected on it.
#[test]
fn the_picture_keeps_colours_cursor_and_selection() {
    let mut p = Pane::new(20, 5);
    p.feed(b"$ \x1b[?1049h\x1b[?25l\x1b]4;1;rgb:12/34/56\x07\x1b]11;rgb:01/02/03\x07\x1b[Hone two");
    p.select_word(rift_mobile::select::Cell { row: 0, col: 4 });
    let q = p.picture();
    assert!(q.alt_screen() && !q.cursor_shown());
    assert_eq!(q.row_text(0), "one two");
    assert_eq!(q.selected_text().as_deref(), Some("two"));
    for i in [1, 256, 257, 258] {
        assert_eq!(q.term.colors()[i], p.term.colors()[i], "{i}");
    }
    assert!(q.term.colors()[1].is_some() && q.term.colors()[257].is_some());
}

/// `take` is the app's to send.
#[test]
fn the_app_takes_a_program() {
    let (mut t, _sink) = owning();
    t.call(|c, now, net| {
        assert!(c.send(now, net, r#"{"t":"take","pane":12}"#));
    });
    assert_eq!(t.gw(0).sent_t("take"), [json!({"t":"take","pane":12})]);
}

/// A new connection finds the program still this phone's: the fresh screen
/// shows as soon as the desktop says so, or a moment later without a word.
#[test]
fn a_program_still_ours_after_a_new_connection_shows_at_once() {
    for said in [true, false] {
        let (mut t, sink) = owning();
        t.drop_sock(0);
        t.advance(backoff_delay(0, 0.5));
        t.connect(1);
        let mut w = welcome_stream();
        w["features"] = json!(["stream", "tall", "owner"]);
        t.recv(1, w);
        t.recv(1, start(900, 40, 5, false));
        t.stream(1, Repaint, 12, 0, b"\x1b[?1049h\x1b[Hfresh");
        if said {
            t.recv(1, json!({"t":"owner","pane":12,"yours":true}));
        } else {
            t.stream(1, Live, 12, 900, b"");
            assert!(has_row(&sink, "mine"));
            t.advance(TAKEN_MS);
        }
        assert!(has_row(&sink, "fresh"), "{said}");
    }
}

#[test]
fn typing_shows_at_once_on_a_slow_connection() {
    use rift_mobile::typing::Shown;
    let (mut t, sink) = streaming(100);
    let look = |sink: &Arc<Mutex<Pane>>| Shown::new(sink.lock().unwrap()).row_text(1);
    t.stream(0, Live, 12, 100, b"$ ");
    let text = |c: &str| format!(r#"{{"t":"text","id":"1","pane":12,"text":"{c}"}}"#);
    assert!(t.send(&text("l")));
    assert_eq!(look(&sink), "$", "nothing is known of this program yet");
    // the guesses' clock is the terminal's own
    std::thread::sleep(std::time::Duration::from_millis(60));
    t.stream(0, Live, 12, 102, b"l");
    assert!(t.send(&text("s")));
    assert_eq!(look(&sink), "$ ls");
    assert!(
        !has_row(&sink, "$ ls"),
        "the terminal keeps the stream's text"
    );
    assert!(t.send(r#"{"t":"keys","id":"2","pane":12,"keys":["backspace"]}"#));
    assert_eq!(look(&sink), "$ l");
    // a key whose effect is unknown ends it
    assert!(t.send(&text("s")));
    assert!(t.send(r#"{"t":"keys","id":"3","pane":12,"keys":["enter"]}"#));
    assert!(t.send(&text("x")));
    assert_eq!(
        look(&sink),
        "$ ls",
        "what follows Return has no known place"
    );
    // input for another pane is not this one's
    let other = r#"{"t":"text","id":"4","pane":13,"text":"zz"}"#;
    assert!(t.send(other));
    assert_eq!(look(&sink), "$ ls");
}
