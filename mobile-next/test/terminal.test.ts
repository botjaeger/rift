import { describe, expect, it } from "vitest";
import { atEnd, notTracking, tapAction } from "../src/terminal";

describe("atEnd", () => {
  it("is true at the end and within the slop", () => {
    expect(atEnd(500, 1000, 500, 48)).toBe(true);
    expect(atEnd(460, 1000, 500, 48)).toBe(true);
  });
  it("is false once scrolled up", () => {
    expect(atEnd(300, 1000, 500, 48)).toBe(false);
  });
  it("reads a view shrunk by the keyboard as scrolled up: judge it on a gesture's end, not on the shrink's scroll event", () => {
    expect(atEnd(500, 1000, 500, 48)).toBe(true);
    expect(atEnd(500, 1000, 220, 48)).toBe(false);
  });
});

describe("tapAction", () => {
  it("clicks a program at its own size, clicks then falls back to the keyboard when held tall, else the keyboard", () => {
    expect(tapAction({ fullScreen: true, altScreen: true })).toBe("click");
    expect(tapAction({ fullScreen: false, altScreen: true })).toBe("click-or-keyboard");
    expect(tapAction({ fullScreen: false })).toBe("keyboard");
    expect(tapAction({ fullScreen: false, altScreen: false })).toBe("keyboard");
  });
  it("tells the gateway's not-tracking refusal from other errors", () => {
    expect(notTracking("the program does not track the mouse")).toBe(true);
    expect(notTracking("the window in use keeps its size: a tap has no cell to land on")).toBe(false);
  });
});
