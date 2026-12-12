/** A running block's clock: `252000` → `4:12`, `3723000` → `1:02:03`. */
export function formatClock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
}

/**
 * A command line as typed, with the keyboard's smart punctuation undone: iOS (Smart
 * Punctuation, on by default and not switched off by autoCorrect) turns `--` into an em dash and
 * quotes into curly ones, which no shell reads as flags or quotes.
 */
export function plainPunctuation(text: string): string {
  return text.replace(/\u2014/g, "--").replace(/[\u201c\u201d]/g, '"').replace(/[\u2018\u2019]/g, "'");
}

/** The one character (UTF-16 unit) typed into `next` compared with `prev`, or null for any other edit. */
export function insertedChar(prev: string, next: string): string | null {
  if (next.length !== prev.length + 1) return null;
  let i = 0;
  while (i < prev.length && prev[i] === next[i]) i++;
  if (next.slice(i + 1) !== prev.slice(i)) return null;
  return next[i]!;
}

/** A gateway's `os` as people write it (`macos` → `macOS`); anything else as sent. */
export function osName(os: string): string {
  const names: Record<string, string> = {
    macos: "macOS",
    linux: "Linux",
    windows: "Windows",
  };
  return names[os] ?? os;
}

/**
 * The Settings › About line for this build: its version, then which JavaScript it runs —
 * the bundle it shipped with, or an over-the-air update by its number (`update`, from
 * release.ts), else by when it was published.
 */
export function appVersionText(
  version: string,
  updates: { enabled: boolean; embedded: boolean; createdAt: Date | null; update: number },
): string {
  if (!updates.enabled) return `${version} · updates off`;
  if (updates.embedded || !updates.createdAt) return `${version} · as installed`;
  if (updates.update > 0) return `${version} · update ${updates.update}`;
  const when = updates.createdAt.toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
  return `${version} · update of ${when}`;
}

/** Settings › About's update line, from the last check (ota.ts OtaStatus). */
export function updateStatusText(
  check: { state: "idle" | "checking" | "downloaded" | "none" | "failed"; at: number | null },
  pending: boolean,
): string {
  if (pending) return "An update is ready and applies when the app restarts.";
  const when = check.at === null ? "" : ` · ${new Date(check.at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`;
  switch (check.state) {
    case "checking":
      return "Checking for updates…";
    case "none":
      return `Up to date${when}`;
    case "downloaded":
      return "Downloading the update…";
    case "failed":
      return `Could not check for updates${when}. Check now tries again.`;
    default:
      return "Not checked yet";
  }
}

/**
 * A screen reader's label from its parts: the empty ones dropped, a part equal to one already said
 * dropped, and a part that opens with one already said ("Idle · last: make") said without it
 * ("project1, Idle, last: make", never "project1, Idle, Idle · last: make"). Case does not make
 * a part new ("in use" then "In use · 1 ms" reads "in use, 1 ms").
 */
export function spokenLabel(...parts: (string | null | undefined | false)[]): string {
  const said: string[] = [];
  // compared in place, never on a lower-cased copy: "İ" lower-cases to two units, and a slice by
  // the copy's length cut the next part ("İzmir, uild")
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  for (const part of parts) {
    let p = part || "";
    for (const s of said) if (p.startsWith(" · ", s.length) && same(p.slice(0, s.length), s)) p = p.slice(s.length + 3);
    if (p && !said.some((s) => same(s, p))) said.push(p);
  }
  return said.join(", ");
}
