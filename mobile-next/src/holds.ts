// Attachments sent ahead: an image or file goes to the computer as soon as it is in a message box
// (feature `upload_hold`), which keeps it without pasting; Send then only asks for the paste. An
// older computer, or a hold that failed, gets the whole upload at Send as before.

import type { PendingItem, PendingView } from "./pending";

type Result = { ok: true; file?: string } | { ok: false; code: string; message: string };
type Sendable = Exclude<PendingItem, { kind: "text" }>;

/** What holding needs of the app (fleet.ts), passed in so this file stays free of it. */
export interface HoldDeps {
  canHold(host: string, ext?: string): boolean;
  holdUpload(host: string, pane: number, b64: string, ext?: string): Promise<Result>;
  attachHeld(host: string, pane: number, file: string, what: "image" | "file"): Promise<Result>;
  uploadImage(host: string, pane: number, b64: string, ext?: string): Promise<Result>;
  dropHeld(host: string, file: string): void;
}

/** Times one item is sent ahead: the connection may be lost half way, each time. */
export const HOLD_TRIES = 3;

interface Hold {
  host: string;
  /** The file's name on the computer once it is there; null: it is not, Send uploads it. */
  file: Promise<string | null>;
  tries: number;
  /** Lost with the connection: sent again once the computer is back. */
  lost: boolean;
  /** On its way to the program, or there: the file is the program's now, never deleted from here. */
  spent: boolean;
}

const extOf = (item: Sendable) => (item.kind === "file" ? item.ext : undefined);

export class Holds {
  private holds = new Map<number, Hold>();

  constructor(private deps: HoldDeps) {}

  /** Sends ahead what `boxes` newly hold, and deletes from the computer what left them unsent. */
  sync(boxes: Iterable<[string, PendingView]>): void {
    const here = new Set<number>();
    for (const [box, view] of boxes) {
      const at = box.lastIndexOf(":");
      const host = box.slice(0, at);
      for (const item of view.items) {
        if (item.kind === "text") continue;
        here.add(item.id);
        const h = this.holds.get(item.id);
        if (h && (!h.lost || h.spent || h.tries >= HOLD_TRIES)) continue;
        if (this.deps.canHold(host, extOf(item))) this.start(host, Number(box.slice(at + 1)), item, (h?.tries ?? 0) + 1);
      }
    }
    for (const [id, h] of this.holds) {
      if (here.has(id)) continue;
      this.holds.delete(id);
      if (!h.spent) void h.file.then((file) => file !== null && this.deps.dropHeld(h.host, file));
    }
  }

  private start(host: string, pane: number, item: Sendable, tries: number): void {
    const hold: Hold = { host, file: Promise.resolve(null), tries, lost: false, spent: false };
    // known before the upload starts: it may change the app's state, which syncs again
    this.holds.set(item.id, hold);
    hold.file = this.deps.holdUpload(host, pane, item.b64, extOf(item)).then(
      (r) => {
        if (r.ok) return r.file ?? null;
        hold.lost = r.code === "disconnected";
        return null;
      },
      () => null,
    );
  }

  /**
   * Puts `item` into the pane's program: the paste alone when the computer has it (waiting for one
   * still on its way), else the whole upload. `ahead`: only the paste went now.
   */
  async deliver(host: string, pane: number, item: Sendable): Promise<{ result: Result; ahead: boolean }> {
    const h: Hold = this.holds.get(item.id) ?? { host, file: Promise.resolve(null), tries: 0, lost: false, spent: false };
    h.spent = true;
    this.holds.set(item.id, h);
    const file = await h.file;
    if (file !== null) {
      const result = await this.deps.attachHeld(host, pane, file, item.kind);
      if (result.ok) return { result, ahead: true };
      if (result.code !== "no_file") {
        // still there for another Send, and to delete if the item is removed instead
        h.spent = false;
        return { result, ahead: true };
      }
    }
    const result = await this.deps.uploadImage(host, pane, item.b64, extOf(item));
    if (!result.ok) {
      h.spent = false;
      h.file = Promise.resolve(null);
      h.lost = result.code === "disconnected";
    }
    return { result, ahead: false };
  }
}
