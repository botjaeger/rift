import { describe, expect, it, vi } from "vitest";
import { CAMERA_DENIED, PHOTO_UNREADABLE, pickedPhoto, shrunkSize } from "../src/photo";

const PNG = "iVBORw0KGgo=";
const taken = { canceled: false, assets: [{ base64: PNG }] };

describe("a photo from the library or the camera", () => {
  it("returns the photo's base64", async () => {
    expect(await pickedPhoto({ launch: async () => taken })).toEqual({ ok: true, b64: PNG });
  });
  it("a cancel is nothing, not an error", async () => {
    expect(await pickedPhoto({ launch: async () => ({ canceled: true, assets: null }) })).toBeNull();
  });
  it("asks for the camera first and does not open it when refused", async () => {
    const launch = vi.fn(async () => taken);
    expect(await pickedPhoto({ camera: async () => ({ granted: false }), launch })).toEqual({ ok: false, message: CAMERA_DENIED });
    expect(launch).not.toHaveBeenCalled();
  });
  it("a permission request that throws is a refusal", async () => {
    const launch = vi.fn(async () => taken);
    expect(await pickedPhoto({ camera: () => Promise.reject(new Error("no")), launch })).toEqual({ ok: false, message: CAMERA_DENIED });
    expect(launch).not.toHaveBeenCalled();
  });
  it("opens the camera once it is allowed", async () => {
    expect(await pickedPhoto({ camera: async () => ({ granted: true }), launch: async () => taken })).toEqual({ ok: true, b64: PNG });
  });
  it("says so when the picker fails or gives no data, and when the photo is too large", async () => {
    expect(await pickedPhoto({ launch: () => Promise.reject(new Error("x")) })).toEqual({ ok: false, message: PHOTO_UNREADABLE });
    expect(await pickedPhoto({ launch: async () => ({ canceled: false, assets: [{ base64: null }] }) })).toEqual({ ok: false, message: PHOTO_UNREADABLE });
    const big = "A".repeat(15 * 1024 * 1024);
    const r = await pickedPhoto({ launch: async () => ({ canceled: false, assets: [{ base64: big }] }) });
    expect(r).toMatchObject({ ok: false });
    expect((r as { message: string }).message).toContain("larger than");
  });
  it("sends a camera's photo scaled down, and the photo itself when it could not be", async () => {
    const big = { canceled: false, assets: [{ base64: PNG, uri: "file:///p.jpg", width: 4032, height: 3024 }] };
    const shrink = vi.fn(async () => "/9j/4AAQ");
    expect(await pickedPhoto({ launch: async () => big, shrink })).toEqual({ ok: true, b64: "/9j/4AAQ" });
    expect(shrink).toHaveBeenCalledWith("file:///p.jpg", { width: 4032, height: 3024 });
    expect(await pickedPhoto({ launch: async () => big, shrink: async () => null })).toEqual({ ok: true, b64: PNG });
  });
  it("scales the long side to 2000 and leaves screenshots alone", () => {
    expect(shrunkSize({ width: 4032, height: 3024 })).toEqual({ width: 2000 });
    expect(shrunkSize({ width: 3024, height: 4032 })).toEqual({ height: 2000 });
    for (const [width, height] of [[1320, 2868], [2752, 2064], [3000, 100]] as const) expect(shrunkSize({ width, height })).toBeNull();
  });
});
