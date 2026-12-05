//! A window's stream as a phone got it (`RIFT_STREAM_TRACE`), replayed into
//! the phone's `Pane`: the digest after every event, to set beside the
//! digests the window and the app logged.
//! `RIFT_REPLAY_STREAM=<file> cargo test -p rift-mobile --test replay_stream -- --ignored --nocapture`

use rift_mobile::Pane;
use rift_mobile::conn::digest::{HISTORY, text_digest};

#[test]
#[ignore = "needs a recorded stream"]
fn a_recorded_stream_replayed_into_the_phone() {
    let path = std::env::var("RIFT_REPLAY_STREAM").expect("RIFT_REPLAY_STREAM");
    let trace = std::fs::read(path).unwrap();
    let mut pane: Option<Pane> = None;
    let mut pos = 0u64;
    let mut at = 0;
    let mut last = String::new();
    while at < trace.len() {
        let end = trace[at..].iter().position(|b| *b == b'\n').unwrap() + at;
        let head = std::str::from_utf8(&trace[at..end]).unwrap().to_string();
        at = end + 1;
        let f: Vec<&str> = head.trim_start_matches("--- ").split(' ').collect();
        let size = |s: &str| {
            let (c, r) = s.split_once('x').unwrap();
            (c.parse::<usize>().unwrap(), r.parse::<usize>().unwrap())
        };
        let mut take = |n: usize| {
            let b = trace[at..at + n].to_vec();
            if n > 0 {
                at += n + 1;
            }
            b
        };
        match f[0] {
            "start" => {
                let seq: u64 = f[1].parse().unwrap();
                let (c, r) = size(f[2]);
                let resume = f[3] == "1";
                let bytes = take(f[4].parse().unwrap());
                if resume {
                    assert_eq!(pos, seq, "a resume where the terminal does not end");
                } else {
                    let mut p = Pane::new(c, r);
                    p.feed(&bytes);
                    pane = Some(p);
                    pos = seq;
                }
            }
            "bytes" => {
                let seq: u64 = f[1].parse().unwrap();
                let bytes = take(f[2].parse().unwrap());
                let p = pane.as_mut().unwrap();
                let end = seq + bytes.len() as u64;
                if end <= pos {
                    continue;
                }
                assert!(seq <= pos, "bytes missing: {pos} .. {seq}");
                p.feed(&bytes[(pos - seq) as usize..]);
                pos = end;
            }
            "resize" => {
                let seq: u64 = f[1].parse().unwrap();
                assert_eq!(seq, pos, "a resize away from the end");
                let (c, r) = size(f[2]);
                pane.as_mut().unwrap().resize(c, r);
            }
            _ => {}
        }
        if let Some(p) = pane.as_ref() {
            let d = text_digest(&p.term, HISTORY);
            if d != last {
                println!("{head:.40} -> {d}");
                last = d;
            }
        }
    }
}
