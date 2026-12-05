import { describe, expect, it } from "vitest";
import { ANSWER_WINDOW_MS, SPEED_SAMPLES, SpeedMeter, bytesText, rateText, rates, summarize, verdict } from "../src/protocol/speed";

describe("SpeedMeter", () => {
  it("keeps the core's echo and scroll timings apart", () => {
    const m = new SpeedMeter(0);
    m.echoed("input", 80);
    m.echoed("scroll", 45);
    m.echoed("input", 60);
    const s = m.snapshot(2000);
    expect(s.echo).toEqual([80, 60]);
    expect(s.scroll).toEqual([45]);
  });

  it("takes the core's traffic counts as they are: each report replaces the last", () => {
    const m = new SpeedMeter(0);
    m.traffic(1_000, 100, 3);
    m.traffic(5_000, 300, 12);
    expect(m.snapshot(10)).toMatchObject({ bytesIn: 5_000, bytesOut: 300, frames: 12 });
  });

  it("keeps the last SPEED_SAMPLES round trips and starts over on reset", () => {
    const m = new SpeedMeter(0);
    for (let i = 1; i <= SPEED_SAMPLES + 5; i++) m.pong(i);
    for (let i = 1; i <= SPEED_SAMPLES + 2; i++) m.echoed("input", i);
    m.traffic(30, 10, 1);
    const s = m.snapshot(1);
    expect(s.rtt).toHaveLength(SPEED_SAMPLES);
    expect(s.rtt[0]).toBe(6);
    expect(s.echo).toHaveLength(SPEED_SAMPLES);
    expect([s.bytesIn, s.bytesOut]).toEqual([30, 10]);
    m.reset(50);
    expect(m.snapshot(60)).toMatchObject({ since: 50, bytesIn: 0, bytesOut: 0, frames: 0, rtt: [], echo: [], scroll: [] });
  });

  it("answers for ANSWER_WINDOW_MS after an input", () => {
    const m = new SpeedMeter(0);
    expect(m.answering(100)).toBe(false);
    m.input(100);
    expect(m.answering(100 + ANSWER_WINDOW_MS - 1)).toBe(true);
    expect(m.answering(100 + ANSWER_WINDOW_MS)).toBe(false);
  });
});

describe("speed summaries", () => {
  it("summarizes samples: median, slowest 5 %, range and jitter", () => {
    expect(summarize([])).toBeNull();
    const s = summarize([40, 60, 50, 200, 50])!;
    expect(s).toMatchObject({ last: 50, median: 50, p95: 200, min: 40, max: 200, count: 5 });
    // |60-40| + |50-60| + |200-50| + |50-200| = 330 over 4 steps
    expect(s.jitter).toBe(82.5);
    expect(summarize([7])!.jitter).toBe(0);
  });

  it("gives rates only between snapshots of one connection", () => {
    const a = { since: 0, at: 1000, bytesIn: 1000, bytesOut: 100, frames: 2, rtt: [], echo: [], scroll: [] };
    const b = { ...a, at: 3000, bytesIn: 5000, bytesOut: 300, frames: 12 };
    expect(rates(a, b)).toEqual({ inPerSec: 2000, outPerSec: 100, framesPerSec: 5 });
    expect(rates(null, b)).toBeNull();
    expect(rates({ ...a, since: -1 }, b)).toBeNull();
    expect(rates(b, b)).toBeNull();
  });

  it("words sizes and speeds", () => {
    expect(rateText(820)).toBe("820 B/s");
    expect(rateText(12_400)).toBe("12.4 KB/s");
    expect(rateText(3_100_000)).toBe("3.1 MB/s");
    expect(bytesText(640)).toBe("640 B");
    expect(bytesText(2_500_000)).toBe("2.5 MB");
    expect(verdict(30).word).toBe("Fast");
    expect(verdict(120).word).toBe("Fair");
    expect(verdict(450)).toEqual({ word: "Slow", tone: "bad" });
  });
});
