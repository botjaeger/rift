import { useFocusEffect, useLocalSearchParams, useRouter } from "expo-router";
import { useRef, useState } from "react";
import { Pressable, ScrollView, Text, useWindowDimensions, View } from "react-native";
import { hostHome, tildePath } from "@/chips";
import { canOperate, hasFeature, opensIn } from "@/fleet";
import { cdSafe, folderChips, folderName, launchCommands, PROGRAMS, withRun, type Program } from "@/launch";
import { fleet, useApp } from "@/runtime";
import { findPane } from "@/topology";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { basePane, canNewPane } from "./newTab";
import { ErrorText } from "./Notice";
import { ProgramMark } from "./ProgramMark";
import { SheetButtons, SheetFrame } from "./SheetFrame";
import { canStartTab, StartTab } from "./StartTab";
import { CONTROL_FONT_SCALE, font, radius, space, makeStyles, useColors, useStacked } from "./theme";
import { useActionScope } from "./useActionScope";
import { useLaunch, type Start } from "./useLaunch";

export type NewMode = "tab" | "split";

/** A folder row's height. */
const ROW = 48;

/** A folder opened in the sheet (Browse…): what the computer lists in it. */
interface Browsed {
  cwd: string;
  parent: boolean;
  dirs: readonly string[];
}

/**
 * The New tab sheet: the folders started in of late (the pane's own first, the chosen one with a
 * ✓) and Browse…, which walks the computer's folders in place; under them the programs, each a tile
 * that starts it there at once. Route params: `key` the computer; `pane` the pane it was opened from
 * (a tab opens beside its tab, a split splits it; without one the tab opens beside the computer's
 * active one); `mode` "split": Split this tab (the pane's menu); `from` where it was opened
 * (useLaunch); `run` a command to run in the new shell (Home's search), started as the sheet opens.
 * Each start goes through Run this? first when Settings › Ask before running is on. With Rift
 * closed on the computer it is the Open a tab step instead (a shell only). View-only devices get
 * no start.
 */
export function NewSheet({ initial }: { initial?: NewMode }) {
  const params = useLocalSearchParams<{ key: string; pane?: string; mode?: string; from?: string; run?: string }>();
  const key = params.key;
  const router = useRouter();
  const styles = useStyles();
  const colors = useColors();
  const { height } = useWindowDimensions();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === key);
  const home = hostHome(host?.windows);
  const fromId = params.pane === undefined ? NaN : Number(params.pane);
  const from = host && Number.isSafeInteger(fromId) ? findPane(host.windows, fromId) : null;
  // Split this tab only from a pane that can split (its Rift opens panes, the pane is in a window)
  const splittable = !!host && !!from && canNewPane(host, fromId);
  const mode: NewMode = (initial ?? (params.mode === "split" ? "split" : "tab")) === "split" && splittable ? "split" : "tab";
  // a folder row tapped; null: the start's own folder
  const [chosen, setChosen] = useState<string | null>(null);
  const [browsed, setBrowsed] = useState<Browsed | null>(null);
  const [looking, setLooking] = useState(false);
  const [browseError, setBrowseError] = useState<string | null>(null);
  // the pane the new one starts from: the split pane, else the pane opened from, else the active one
  const startPane = from ? fromId : host ? basePane(host) : null;
  const launch = useLaunch({ host, kind: mode === "split" ? "pane" : "tab", pane: from ? fromId : null, from: params.from });
  const online = host?.conn.status === "open";
  const name = host?.record.name ?? "";
  const loc = host && startPane !== null ? findPane(host.windows, startPane) : null;
  const own = loc?.pane.cwd ?? null;
  const inFolder = opensIn(host);
  const folders = folderChips(own, s.recentFolders[key] ?? [], inFolder);
  // the folder opened in Browse…, else the chosen one; one its row no longer shows (gone from the
  // computer) falls back to the pane's own
  const folder = browsed ? browsed.cwd : chosen !== null && folders.includes(chosen) ? chosen : own;
  const closed = !!host && canStartTab(host);
  const run = params.run?.trim() || null;
  const canStart = !!host && online && canOperate(host) && !closed && startPane !== null;

  const start = (program: Program) => {
    const cds = launchCommands(program, own, folder, inFolder);
    launch.pick({ program, commands: program.command === null ? withRun(cds, run) : cds, folder, cwd: inFolder ? folder : null } satisfies Start);
  };
  // a command typed on Home starts as the sheet opens; a failure leaves the sheet to try again from.
  // On focus, after useLaunch's own visit began there: started from a plain effect it ran before
  // that, so its result counted as an older visit's and the sheet stayed open over the new tab
  const started = useRef(false);
  const [auto, setAuto] = useState(run !== null);
  useFocusEffect(() => {
    if (run === null || !canStart || started.current) return;
    started.current = true;
    start(PROGRAMS[0]!);
  });
  if (auto && (launch.error !== null || launch.ask !== null)) setAuto(false);

  // Browse…: the computer lists a folder (feature `dirs_path`); an older Rift has its Change folder sheet
  const scope = useActionScope(`${key}:${startPane}`);
  const look = async (path?: string) => {
    if (startPane === null || looking) return;
    if (!hasFeature(host, "dirs_path")) return router.push({ pathname: "/chips", params: { key, pane: String(startPane), menu: "dirs" } });
    const current = scope.capture();
    setLooking(true);
    setBrowseError(null);
    const r = await fleet.chipMenu(key, startPane, "dirs", path);
    if (!current()) return;
    setLooking(false);
    if (!r.ok) return setBrowseError(r.message);
    if (r.msg.cwd === null) return setBrowseError("The computer did not say which folder this is.");
    setBrowsed({ cwd: r.msg.cwd, parent: r.msg.parent, dirs: r.msg.dirs });
  };
  const up = () => {
    setBrowseError(null);
    setBrowsed(null);
  };
  const within = (cwd: string, dir: string) => (cwd.endsWith("/") ? cwd + dir : `${cwd}/${dir}`);
  const above = (cwd: string) => cwd.replace(/\/[^/]+\/?$/, "") || "/";
  // a typed cd cannot carry every folder's name: those only with the folder in the open itself
  const dirs = browsed ? browsed.dirs.filter((d) => inFolder || cdSafe(within(browsed.cwd, d))) : [];

  let body;
  let footer = null;
  if (!host) body = <SheetNote error>Computer not found.</SheetNote>;
  else if (!online) body = <SheetNote>{`${name} is offline. Open this again when it is back.`}</SheetNote>;
  else if (!canOperate(host)) body = <SheetNote>This device can only view; it cannot open tabs.</SheetNote>;
  else if (closed) body = <StartTab host={host} onOpened={launch.finish} />;
  else if (startPane === null) body = <SheetNote>{`${name} has no tab to open one beside.`}</SheetNote>;
  else if (launch.ask) {
    body = <ConfirmProgram start={launch.ask} host={name} />;
    footer = <ConfirmProgramButtons busy={launch.busy} onRun={() => void launch.go(launch.ask!)} onCancel={() => (run === null ? launch.setAsk(null) : launch.close())} />;
  } else if (auto) body = <SheetNote>{`Opening a tab on ${name} for ${run}`}</SheetNote>;
  else {
    const rows = browsed
      ? [
          ...(browsed.parent ? [{ key: "..", name: "Parent folder", path: "", on: false, into: true, press: () => void look(above(browsed.cwd)) }] : []),
          ...dirs.map((d) => ({ key: d, name: d, path: "", on: false, into: true, press: () => void look(within(browsed.cwd, d)) })),
        ]
      : [
          ...folders.map((f) => ({
            key: f,
            name: folderName(tildePath(f, home)),
            // two folders of one name: where each is
            path: folders.some((o) => o !== f && folderName(o) === folderName(f)) ? tildePath(f, home) : "",
            on: f === folder,
            into: false,
            press: () => setChosen(f === own ? null : f),
          })),
          { key: "browse", name: "Browse…", path: "", on: false, into: true, press: () => void look() },
        ];
    body = (
      <ScrollView
        key={browsed?.cwd ?? "recent"}
        // as tall in a folder as on the recent ones, so the tiles stay under the thumb
        style={[styles.list, { height: Math.min(Math.max(5, folders.length + 1) * ROW, height * 0.45) }]}
        accessibilityRole={browsed ? undefined : "radiogroup"}
        accessibilityLabel={browsed ? tildePath(browsed.cwd, home) : "Folder"}
      >
        {rows.map((r) => (
          <Pressable
            key={r.key}
            accessibilityRole={r.into ? "button" : "radio"}
            accessibilityLabel={r.into ? r.name : tildePath(r.key, home)}
            accessibilityHint={r.into ? "Opens the folder on the computer" : undefined}
            accessibilityState={r.into ? { disabled: launch.busy || looking } : { checked: r.on, disabled: launch.busy }}
            disabled={launch.busy || (r.into && looking)}
            onPress={r.press}
            style={({ pressed }) => [styles.row, (r.on || pressed) && styles.rowOn]}
          >
            <Text style={styles.rowName} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {r.name}
            </Text>
            <Text style={styles.rowPath} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {r.path}
            </Text>
            {r.on ? <Icon name="check" size={18} color={colors.accent} /> : null}
            {r.into ? <Icon name="forward" size={16} color={colors.textMuted} /> : null}
          </Pressable>
        ))}
        {browsed && dirs.length === 0 ? <Text style={styles.empty}>No folders in here.</Text> : null}
      </ScrollView>
    );
    footer = (
      <View style={styles.tiles}>
        {PROGRAMS.map((p) => (
          <ProgramButton key={p.id} program={p} where={folder === null ? null : tildePath(folder, home)} disabled={launch.busy} onPress={() => start(p)} />
        ))}
      </View>
    );
  }
  // the NewPartial board: the one way on, the primary button
  if (launch.opened !== null) footer = <Button label="Go to the new pane" variant="primary" onPress={() => launch.finish(launch.opened ?? undefined)} />;
  const asking = canStart && !!launch.ask;
  const title = mode === "split" ? "Split this tab" : "New tab";
  const note = !host || !online || !canOperate(host) || (!closed && startPane === null);
  const error = launch.error ?? browseError;

  return (
    <SheetFrame
      board="new"
      fit
      title={asking ? confirmTitle(launch.ask!, name) : browsed ? tildePath(browsed.cwd, home) : title}
      titleMono={!asking && !!browsed}
      subtitle={asking ? title : note || closed ? (name ? `${name}${online ? "" : " · offline"}` : "Computer not found") : undefined}
      onClose={launch.close}
      onBack={!asking && browsed ? up : undefined}
      // a question has Cancel / Run, never a ✕ beside them
      done={!asking}
      footer={footer}
      bodyStyle={note || closed || asking || auto ? undefined : styles.listBody}
    >
      {body}
      {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
    </SheetFrame>
  );
}

/** A program's tile: its mark over its name; a tap starts it in the folder. */
function ProgramButton({ program, where, disabled, onPress }: { program: Program; where: string | null; disabled: boolean; onPress: () => void }) {
  const styles = useStyles();
  // the accessibility sizes: two tiles a row
  const stacked = useStacked();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`Open ${program.title}${where === null ? "" : ` in ${where}`}`}
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [styles.tile, stacked && styles.tileStacked, pressed && styles.pressed, disabled && styles.disabled]}
    >
      <ProgramMark program={program.command} size={22} />
      <Text style={styles.tileText} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.8} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {program.title}
      </Text>
    </Pressable>
  );
}

/** The question's title: "Run Claude Code on MacBook Pro?". */
export const confirmTitle = (start: Start, host: string) => `Run ${start.program.title} on ${host}?`;

/**
 * Ask before running (Settings): what a tile types is shown before it is typed,
 * as the Confirm sheet shows a command; the question is the sheet's title (`confirmTitle`). Its
 * Cancel / Run are `ConfirmProgramButtons`, in the sheet's foot.
 */
export function ConfirmProgram({ start }: { start: Start; host?: string }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={styles.confirm}>
      <View style={styles.command} accessible accessibilityLabel={`Command: ${start.commands.join(", then ")}`}>
        {start.commands.map((c) => (
          <Text key={c} style={styles.commandText}>
            <Text style={{ color: colors.terminal.dim }}>❯ </Text>
            {c}
          </Text>
        ))}
      </View>
      <Text style={styles.askNote}>Shown because Settings › Ask before running is on. It is typed in the new shell.</Text>
    </View>
  );
}

/** ConfirmProgram's Run over Cancel (as Run this? has them), for the sheet's foot. Run goes on to Face ID if that is on too. */
export function ConfirmProgramButtons({ busy, onRun, onCancel }: { busy: boolean; onRun: () => void; onCancel: () => void }) {
  return (
    <SheetButtons column>
      <Button label="Run" variant="primary" disabled={busy} onPress={onRun} />
      <Button label="Cancel" variant="quiet" disabled={busy} onPress={onCancel} />
    </SheetButtons>
  );
}

/** What fills a sheet that cannot start anything: the text colour, red for a computer not found. */
export function SheetNote({ children, error }: { children: string; error?: boolean }) {
  const styles = useStyles();
  return (
    <View style={styles.sheetNote} accessible accessibilityRole={error ? "alert" : "text"}>
      <Text style={[styles.sheetNoteText, error && styles.sheetNoteError]}>{children}</Text>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  pressed: { opacity: 0.7 },
  disabled: { opacity: 0.4 },
  // the rows follow the header's hairline
  listBody: { paddingBottom: 0 },
  list: { marginHorizontal: -space.lg },
  row: { height: ROW, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: space.lg },
  rowOn: { backgroundColor: colors.surface },
  rowName: { ...font.nameSmall, color: colors.textBright, flexShrink: 1 },
  rowPath: { ...font.mono, color: colors.textMuted, flex: 1, minWidth: 0 },
  empty: { ...font.bodySmall, color: colors.textMuted, paddingHorizontal: space.lg, paddingVertical: 14 },
  tiles: { flexDirection: "row", flexWrap: "wrap", gap: 8, paddingTop: 4 },
  tile: { flexGrow: 1, flexBasis: 0, minWidth: 0, height: 72, paddingHorizontal: 4, gap: 8, alignItems: "center", justifyContent: "center", borderRadius: radius.control, backgroundColor: colors.surface },
  tileStacked: { flexBasis: "45%" },
  tileText: { ...font.labelSmall, color: colors.textBright },
  confirm: { gap: 10 },
  askNote: { ...font.bodySmall, color: colors.textMuted },
  command: { borderRadius: radius.control, backgroundColor: colors.terminal.ground, padding: 12 },
  commandText: { ...font.mono, color: colors.terminal.ink },
  sheetNote: { paddingTop: 16 },
  sheetNoteText: { ...font.bodySmall, color: colors.text },
  sheetNoteError: { color: colors.error },
  error: { paddingVertical: 8 },
}));
