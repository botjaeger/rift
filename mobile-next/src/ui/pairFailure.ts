import type { PairFailure } from "@/fleet";

/** A pairing failure only a new code mends (spent or expired, or another computer answered): Scan again, never Try again. */
export const needsNewCode = (failure: PairFailure): boolean => failure === "auth" || failure === "key_mismatch" || failure === "invalid";
