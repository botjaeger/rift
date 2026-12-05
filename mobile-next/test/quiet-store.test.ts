import { describe, expect, it } from "vitest";
import { BatchedStore } from "../src/protocol/batch";

describe("a quiet write", () => {
  it("changes what peek reads, tells no listener, and goes out with the next publish", () => {
    let t = 0;
    const s = new BatchedStore({ n: 0, m: 0 }, 100, () => t);
    let heard = 0;
    s.subscribe(() => heard++);
    s.quiet((v) => ({ ...v, n: 1 }));
    expect(s.peek().n).toBe(1);
    expect(s.getSnapshot().n).toBe(0);
    expect(heard).toBe(0);
    t = 1000;
    s.update((v) => ({ ...v, m: 1 }));
    s.flush();
    expect(heard).toBe(1);
    expect(s.getSnapshot()).toEqual({ n: 1, m: 1 });
  });
});
