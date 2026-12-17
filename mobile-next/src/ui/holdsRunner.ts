import { Holds } from "@/holds";
import { pending } from "@/pending";
import { fleet } from "@/runtime";

/** Attachments sent ahead (holds.ts) on the app's fleet. */
export const holds = new Holds({
  canHold: (h, ext) => fleet.canHold(h, ext),
  holdUpload: (h, p, b64, ext) => fleet.holdUpload(h, p, b64, ext),
  attachHeld: (h, p, file, what) => fleet.attachHeld(h, p, file, what),
  uploadImage: (h, p, b64, ext) => fleet.uploadImage(h, p, b64, ext),
  dropHeld: (h, file) => fleet.dropHeld(h, file),
});

let started = false;

/** Follows every message box, and the computers coming back. Started by the first box; it stays for the app's run. */
export function startHolds(): void {
  if (started) return;
  started = true;
  const sync = () => holds.sync(pending.boxes());
  pending.subscribe(sync);
  fleet.store.subscribe(sync);
  sync();
}
