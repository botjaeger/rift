/**
 * A count of what needs you, in words: "1 needs you", "4 need you". The one place the app says it
 * (the grid button, the Computers line); the lock screen's Live Activity says it the same way in
 * Swift (targets/RiftLive/RiftLiveWidget.swift `needYou`), held to this by test/need-you.test.ts.
 */
export const needYou = (n: number): string => `${n} ${n === 1 ? "needs" : "need"} you`;
