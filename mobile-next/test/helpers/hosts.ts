// The computers and tabs the tests of Home and the Tabs sheet list.
import type { HostView } from "../../src/fleet";
import type { RowContext } from "../../src/now";
import type { ConnState } from "../../src/protocol/client";
import type { Pane, Tab, Waiting } from "../../src/protocol/types";

export const NOW = Date.UTC(2026, 11, 7, 12);

export const conn = (over: Partial<ConnState> = {}): ConnState =>
  ({
    status: "open",
    path: { kind: "lan", address: "192.168.1.15:7878" },
    paths: [],
    attempt: 0,
    error: null,
    failure: null,
    retryAt: null,
    retryInMs: null,
    since: null,
    closing: null,
    ...over,
  }) as ConnState;

export const pane = (id: number, extra: Partial<Pane> = {}): Pane => ({ id, active: true, cwd: null, job: null, last_command: null, last_exit: null, ...extra }) as Pane;
export const tab = (index: number, title: string, panes: Pane[], extra: Partial<Tab> = {}): Tab => ({ index, title, active: index === 0, panes, ...extra }) as Tab;
export const ask = (prompt: string): Waiting => ({ kind: "choice", prompt, choices: ["Yes", "No"], selected: 0, numbered: false, context: [] }) as Waiting;
export const working = (line: string) => ({ job: "claude", last_command: "claude", running: { started: (NOW - 18_000) / 1000, line, title: "" } as never });

export const host = (key: string, name: string, c: ConnState, tabs: Tab[] = [], extra: object = {}): HostView =>
  ({
    record: { key, name, addresses: [], permission: "operate", pairedAt: "2026-11-03T09:00:00Z", seenAt: NOW - 2 * 3_600_000 },
    conn: c,
    gateway: null,
    welcome: null,
    windows: c.status === "open" ? [{ pid: 1, background: false, tabs }] : [],
    topology: c.status === "open",
    notice: null,
    lastSeen: null,
    ...extra,
  }) as unknown as HostView;

export const ctx: RowContext = { now: NOW, multi: false, waitingSince: () => null, asked: [] };
export const UNREACHABLE = conn({ status: "failed", failure: "gave_up", attempt: 5, path: null });

// the Home render's MacBook Pro: the dev server idles, api failed, project1 works (claude + cargo watch), project2 asks
export const board = () => [
  host("mini", "Mac mini", UNREACHABLE),
  host("mbp", "MacBook Pro", conn(), [
    tab(0, "dev server", [pane(1, { last_command: "pnpm dev", last_exit: 0, cwd: "/Users/me/code/web" })]),
    tab(1, "api", [pane(2, { last_command: "pnpm test --run", last_exit: 1, cwd: "/Users/me/code/api" })]),
    tab(2, "project1", [pane(3, { ...working("Running tests…"), cwd: "/Users/me/code/project1" }), pane(4, { job: "cargo", last_command: "cargo watch" })]),
    tab(3, "project2", [pane(5, { job: "claude", last_command: "claude", waiting: ask("Create file docs/json.md?\nmore"), cwd: "/Users/me/code/project2" })]),
  ]),
];
export const mbpOf = (hosts: HostView[]) => hosts.find((h) => h.record.key === "mbp")!;

/** `n` tabs named project1…projectN: every 8th from the 4th asks (12 of 100), every 3rd works, every 25th failed. */
export const many = (n: number) =>
  Array.from({ length: n }, (_, i) =>
    tab(
      i,
      `project${i + 1}`,
      [
        pane(
          1000 + i,
          i % 8 === 3 && i < 96
            ? { job: "claude", last_command: "claude", waiting: ask(`Edit ${i}?`) }
            : i % 3 === 0
              ? working(`step ${i}`)
              : i % 25 === 24
                ? { last_command: "make", last_exit: 2 }
                : { last_command: "ls", last_exit: 0 },
        ),
      ],
    ),
  );
