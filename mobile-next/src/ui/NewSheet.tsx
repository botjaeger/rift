import { useLocalSearchParams, useRouter } from "expo-router";
import { useState } from "react";
import { Pressable, Text, View } from "react-native";
import { tildePath } from "@/chips";
import { canOperate, opensIn } from "@/fleet";
import { folderChips, launchCommands, PROGRAMS, tileLine, type Program } from "@/launch";
import { useApp } from "@/runtime";
import { findPane, tabTitle } from "@/topology";
import { Tile } from "./Avatar";
import { newFootnote } from "./sheetCopy";
import { Button } from "./Button";
import { FilterChip } from "./FilterChip";
import { spokenLabel } from "./format";
import { basePane, canNewPane } from "./newTab";
import { ErrorText } from "./Notice";
import { Group, Segmented } from "./Rows";
import { SheetButtons, SheetFrame } from "./SheetFrame";
import { canStartTab, StartTab } from "./StartTab";
import { mono, radius, ui, makeStyles, useColors, useStacked } from "./theme";
import { useLaunch, type Start } from "./useLaunch";

export type NewMode = "tab" | "split";

const MODES = [
  { value: "tab", label: "New tab" },
  { value: "split", label: "Split this tab" },
] as const;

/**
 * The New sheet (the UxNew board): a new tab, or this tab split, started in one tap. Route
 * params: `key` the computer; `pane` the pane it was opened from (a tab opens beside its tab, a
 * split splits it; without one the switch is absent and the tab opens beside the computer's
 * active one); `mode` "split" to open on Split this tab; `from` where it was opened (useLaunch).
 *
 * Folder: the chips are where the new one starts (the pane's own folder, first and chosen), then
 * the computer's recent folders; another chip types a cd first. Other… opens Change folder for the
 * pane, whose cd moves the start too. Start: the tile is the button: it opens and runs the
 * program, through Run this? first when Settings › Ask before running is on. With Rift closed on
 * the computer it is the Open a tab step instead (a shell only). View-only devices get no start.
 */
export function NewSheet({ initial }: { initial?: NewMode }) {
  const params = useLocalSearchParams<{ key: string; pane?: string; mode?: string; from?: string }>();
  const key = params.key;
  const router = useRouter();
  const styles = useStyles();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === key);
  const fromId = params.pane === undefined ? NaN : Number(params.pane);
  const from = host && Number.isSafeInteger(fromId) ? findPane(host.windows, fromId) : null;
  // Split this tab only from a pane that can split (its Rift opens panes, the pane is in a window)
  const splittable = !!host && !!from && canNewPane(host, fromId);
  const [chosenMode, setMode] = useState<NewMode>(initial ?? (params.mode === "split" ? "split" : "tab"));
  // a folder chip tapped; null: the start's own folder
  const [chosen, setChosen] = useState<string | null>(null);
  const mode: NewMode = chosenMode === "split" && splittable ? "split" : "tab";
  // the pane the new one starts from: the split pane, else the pane opened from, else the active one
  const startPane = from ? fromId : host ? basePane(host) : null;
  const launch = useLaunch({ host, kind: mode === "split" ? "pane" : "tab", pane: from ? fromId : null, from: params.from });
  const online = host?.conn.status === "open";
  const name = host?.record.name ?? "";
  const loc = host && startPane !== null ? findPane(host.windows, startPane) : null;
  const own = loc?.pane.cwd ?? null;
  const inFolder = opensIn(host);
  const chips = folderChips(own, s.recentFolders[key] ?? [], inFolder);
  // a chosen folder its chip no longer shows (gone from the computer) falls back to the pane's own
  const folder = chosen !== null && chips.includes(chosen) ? chosen : own;
  const closed = !!host && canStartTab(host);

  const start = (p: Program) =>
    launch.pick({ program: p, commands: launchCommands(p, own, folder, inFolder), folder, cwd: inFolder ? folder : null } satisfies Start);
  const other = () => {
    if (startPane === null) return;
    setChosen(null);
    router.push({ pathname: "/chips", params: { key, pane: String(startPane), menu: "dirs" } });
  };

  let body;
  let footer = null;
  if (!host) body = <SheetNote error>Computer not found.</SheetNote>;
  else if (!online) body = <SheetNote>{`${name} is offline. Open this again when it is back.`}</SheetNote>;
  else if (!canOperate(host)) body = <SheetNote>This device can only view; it cannot open tabs.</SheetNote>;
  else if (closed) body = <StartTab host={host} onOpened={launch.finish} />;
  else if (startPane === null) body = <SheetNote>{`${name} has no tab to open one beside.`}</SheetNote>;
  else if (launch.ask) {
    body = <ConfirmProgram start={launch.ask} host={name} />;
    footer = <ConfirmProgramButtons busy={launch.busy} onRun={() => void launch.go(launch.ask!)} onCancel={() => launch.setAsk(null)} />;
  } else
    body = (
      <>
        {splittable ? <Segmented label="Open" options={MODES} value={mode} onChange={(m) => !launch.busy && setMode(m)} /> : null}
        <Group title="Folder">
          <View style={styles.chips}>
            {chips.map((c) => (
              <FilterChip
                key={c}
                label={tildePath(c)}
                middle
                mono
                spokenLabel={c === own ? `${tildePath(c)}, this pane's folder` : tildePath(c)}
                icon={c === own ? "folder" : undefined}
                selected={c === folder}
                disabled={launch.busy}
                onPress={() => setChosen(c === own ? null : c)}
              />
            ))}
            <FilterChip label="Other…" mono spokenLabel="Other folder" selected={false} disabled={launch.busy} onPress={other} />
          </View>
        </Group>
        <Group title="Start">
          <View style={styles.tiles}>
            {PROGRAMS.map((p) => (
              <ProgramTile key={p.id} program={p} folder={folder} kind={mode} disabled={launch.busy} onPress={() => start(p)} />
            ))}
          </View>
        </Group>
        <Footnote>{launch.busy ? "Opening…" : newFootnote(mode, name, loc ? tabTitle(loc.tab) : null)}</Footnote>
      </>
    );
  // the NewPartial board: the one way on, the primary button
  if (launch.opened !== null) footer = <Button label="Go to the new pane" variant="primary" onPress={() => launch.finish(launch.opened ?? undefined)} />;
  // the NewAsk board: the question is the sheet's title, "New" under it
  const asking = !!host && online && canOperate(host) && !closed && startPane !== null && !!launch.ask;

  return (
    <SheetFrame
      board="new"
      // a sheet that only says why (offline, view only, no tab) is as tall as its words
      fit={!online || !host || !canOperate(host) || (!closed && startPane === null) || launch.opened !== null || asking}
      title={asking ? confirmTitle(launch.ask!, name) : "New"}
      subtitle={asking ? "New" : name ? `${name}${online ? "" : " · offline"}` : "Computer not found"}
      onClose={launch.close}
      footer={footer}
      bodyStyle={asking ? styles.askBody : undefined}
    >
      {body}
      {launch.error ? <ErrorText style={styles.error}>{launch.error}</ErrorText> : null}
    </SheetFrame>
  );
}

/** One Start tile (`.tile`): the program's mark over its name and where it starts; the tile is the button. */
function ProgramTile({ program, folder, kind, disabled, onPress }: { program: Program; folder: string | null; kind: NewMode; disabled: boolean; onPress: () => void }) {
  const styles = useStyles();
  // the accessibility sizes: one tile a row, its name and line wrap (two to a row cut them to "Ope…")
  const stacked = useStacked();
  const line = tileLine(program, folder);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spokenLabel(program.title, line)}
      accessibilityHint={kind === "split" ? "Splits this tab and starts it" : "Opens a new tab and starts it"}
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [styles.tile, stacked && styles.tileStacked, pressed && styles.pressed, disabled && styles.disabled]}
    >
      <Tile agent={program.id === "claude"} program={program.command} size={24} radius={6} promptSize={13} logoSize={16} />
      <View style={styles.tileText}>
        <Text style={styles.tileTitle} numberOfLines={stacked ? 2 : 1}>
          {program.title}
        </Text>
        <Text style={styles.tileLine} numberOfLines={stacked ? 3 : 1}>
          {line}
        </Text>
      </View>
    </Pressable>
  );
}

export function Footnote({ children }: { children: string }) {
  const styles = useStyles();
  return <Text style={styles.foot}>{children}</Text>;
}

/** The NewAsk board's question, the sheet's title: "Run Claude Code on MacBook Pro?". */
export const confirmTitle = (start: Start, host: string) => `Run ${start.program.title} on ${host}?`;

/**
 * Ask before running (Settings, the NewAsk board): what a tile types is shown before it is typed,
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
            <Text style={{ color: colors.accent }}>› </Text>
            {c}
          </Text>
        ))}
      </View>
      <Text style={[styles.foot, styles.askNote]}>Shown because Settings › Ask before running is on. It is typed in the new shell.</Text>
    </View>
  );
}

/** ConfirmProgram's Cancel / Run, for the sheet's foot. Run goes on to Face ID if that is on too. */
export function ConfirmProgramButtons({ busy, onRun, onCancel }: { busy: boolean; onRun: () => void; onCancel: () => void }) {
  const styles = useStyles();
  return (
    <SheetButtons>
      <Button label="Cancel" disabled={busy} onPress={onCancel} style={styles.flex} />
      <Button label="Run" variant="primary" disabled={busy} onPress={onRun} style={styles.flex} />
    </SheetButtons>
  );
}

/** What fills a sheet that cannot start anything (the NewOffline, NewViewOnly, NewNoTab and NewNotFound boards): Geist 14.5 in the text colour, red for a computer not found. */
export function SheetNote({ children, error }: { children: string; error?: boolean }) {
  const styles = useStyles();
  return (
    <View style={styles.sheetNote} accessible accessibilityRole={error ? "alert" : "text"}>
      <Text style={[styles.sheetNoteText, error && styles.sheetNoteError]}>{children}</Text>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  flex: { flex: 1 },
  pressed: { opacity: 0.75 },
  disabled: { opacity: 0.4 },
  foot: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18, paddingHorizontal: 4 },
  // the folder chips wrap, 6 apart
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  // `.tile`s two to a row, 8 apart: 98 pt, 12 in, the mark, the name and its line 8 apart
  tiles: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  tile: {
    flexBasis: "47%",
    flexGrow: 1,
    minHeight: 98,
    padding: 12,
    justifyContent: "space-between",
    gap: 8,
    backgroundColor: colors.surface,
    borderWidth: 1,
    borderColor: colors.hairline,
    borderRadius: radius.card,
  },
  tileStacked: { flexBasis: "100%" },
  tileText: { gap: 6 },
  tileTitle: { fontFamily: ui(500), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  tileLine: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12, lineHeight: 16 },
  // the NewAsk board: the command card 12 pt from the sheet's edges (the surface, 12 in), the note 20 in, 12.5
  askBody: { paddingHorizontal: 12 },
  confirm: { gap: 10 },
  askNote: { fontFamily: ui(400), fontSize: 12.5, paddingHorizontal: 8 },
  command: { borderRadius: radius.field, backgroundColor: colors.surface, borderWidth: 1, borderColor: colors.hairline, padding: 12 },
  commandText: { fontFamily: mono, color: colors.textBright, fontSize: 13.5, lineHeight: 20 },
  // `note(..., pad="4px 20px 10px", size=14.5)`
  sheetNote: { paddingHorizontal: 4, paddingTop: 4 },
  sheetNoteText: { fontFamily: ui(400), color: colors.text, fontSize: 14.5, lineHeight: 21 },
  sheetNoteError: { color: colors.error },
  error: { paddingHorizontal: 4 },
}));
