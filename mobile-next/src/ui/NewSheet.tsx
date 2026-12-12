import { useLocalSearchParams, useRouter } from "expo-router";
import { useState } from "react";
import { Pressable, Text, View } from "react-native";
import { hostHome, tildePath } from "@/chips";
import { canOperate, opensIn } from "@/fleet";
import { folderChips, launchCommands, PROGRAMS, tileLine, withRun, type Program } from "@/launch";
import { useApp } from "@/runtime";
import { findPane } from "@/topology";
import { Tile } from "./Avatar";
import { Button } from "./Button";
import { spokenLabel } from "./format";
import { Icon } from "./Icon";
import { basePane, canNewPane } from "./newTab";
import { ErrorText } from "./Notice";
import { CHEVRON, Group, RowCard, RowStack } from "./Rows";
import { SheetButtons, SheetFrame } from "./SheetFrame";
import { canStartTab, StartTab } from "./StartTab";
import { CONTROL_FONT_SCALE, mono, radius, ui, makeStyles, useColors, useStacked } from "./theme";
import { useLaunch, type Start } from "./useLaunch";

export type NewMode = "tab" | "split";

/**
 * The New tab sheet (the Stitch "Top bar · New tab" render, R2 and R4): the Shell and Claude
 * tiles (Shell chosen first), the recent folders on the computer (the chosen one tinted with a
 * ✓; the pane's own folder first), Browse… (Change folder for the pane, whose cd moves the start
 * too), and Open, the sheet's one primary, pinned at the foot. Route params: `key` the computer;
 * `pane` the pane it was opened from (a tab opens beside its tab, a split splits it; without one
 * the tab opens beside the computer's active one); `mode` "split": Split this tab (the pane's
 * menu); `from` where it was opened (useLaunch); `run` a command to run in the new shell (Home's
 * search). Open goes through Run this? first when Settings › Ask before running is on. With Rift
 * closed on the computer it is the Open a tab step instead (a shell only). View-only devices get
 * no start.
 */
export function NewSheet({ initial }: { initial?: NewMode }) {
  const params = useLocalSearchParams<{ key: string; pane?: string; mode?: string; from?: string; run?: string }>();
  const key = params.key;
  const router = useRouter();
  const styles = useStyles();
  const colors = useColors();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === key);
  const home = hostHome(host?.windows);
  const fromId = params.pane === undefined ? NaN : Number(params.pane);
  const from = host && Number.isSafeInteger(fromId) ? findPane(host.windows, fromId) : null;
  // Split this tab only from a pane that can split (its Rift opens panes, the pane is in a window)
  const splittable = !!host && !!from && canNewPane(host, fromId);
  const mode: NewMode = (initial ?? (params.mode === "split" ? "split" : "tab")) === "split" && splittable ? "split" : "tab";
  const [program, setProgram] = useState<Program>(PROGRAMS[0]!);
  // a folder row tapped; null: the start's own folder
  const [chosen, setChosen] = useState<string | null>(null);
  // the pane the new one starts from: the split pane, else the pane opened from, else the active one
  const startPane = from ? fromId : host ? basePane(host) : null;
  const launch = useLaunch({ host, kind: mode === "split" ? "pane" : "tab", pane: from ? fromId : null, from: params.from });
  const online = host?.conn.status === "open";
  const name = host?.record.name ?? "";
  const loc = host && startPane !== null ? findPane(host.windows, startPane) : null;
  const own = loc?.pane.cwd ?? null;
  const inFolder = opensIn(host);
  const folders = folderChips(own, s.recentFolders[key] ?? [], inFolder);
  // a chosen folder its row no longer shows (gone from the computer) falls back to the pane's own
  const folder = chosen !== null && folders.includes(chosen) ? chosen : own;
  const closed = !!host && canStartTab(host);
  const run = params.run?.trim() || null;

  const open = () => {
    const cds = launchCommands(program, own, folder, inFolder);
    launch.pick({ program, commands: program.command === null ? withRun(cds, run) : cds, folder, cwd: inFolder ? folder : null } satisfies Start);
  };
  const browse = () => {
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
  } else {
    body = (
      <>
        <View style={styles.tiles} accessibilityRole="radiogroup" accessibilityLabel="Start">
          {PROGRAMS.map((p) => (
            <ProgramTile key={p.id} program={p} line={tileLine(p, name, run)} selected={p.id === program.id} disabled={launch.busy} onPress={() => setProgram(p)} />
          ))}
        </View>
        <Group title="Recent folders">
          <RowStack>
            {folders.map((f) => {
              const on = f === folder;
              const path = tildePath(f, home);
              return (
                <RowCard key={f} selected={on}>
                  <Pressable
                    accessibilityRole="radio"
                    accessibilityState={{ checked: on, disabled: launch.busy }}
                    accessibilityLabel={f === own ? `${path}, ${from ? "this pane's folder" : "the active pane's folder"}` : path}
                    disabled={launch.busy}
                    onPress={() => setChosen(f === own ? null : f)}
                    style={({ pressed }) => [styles.folder, pressed && styles.pressed]}
                  >
                    <Icon name="folder" size={16} color={on ? colors.accent : colors.textMuted} />
                    <Text style={[styles.folderText, on && styles.folderOn]} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                      {path}
                    </Text>
                    {on ? <Icon name="check" size={15} color={colors.accent} /> : null}
                  </Pressable>
                </RowCard>
              );
            })}
            <RowCard>
              <Pressable accessibilityRole="button" accessibilityLabel="Browse…" accessibilityHint="Opens the folders on the computer" disabled={launch.busy} onPress={browse} style={({ pressed }) => [styles.folder, pressed && styles.pressed]}>
                <Icon name="folder" size={16} color={colors.accent} />
                <Text style={styles.browse} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  Browse…
                </Text>
                <Icon name="forward" size={CHEVRON} color={colors.textMuted} />
              </Pressable>
            </RowCard>
          </RowStack>
        </Group>
      </>
    );
    // R4: Open, the sheet's one primary, pinned at the foot
    footer = <Button label={launch.busy ? "Opening…" : "Open"} variant="primary" busy={launch.busy} onPress={open} maxFontSizeMultiplier={CONTROL_FONT_SCALE} />;
  }
  // the NewPartial board: the one way on, the primary button
  if (launch.opened !== null) footer = <Button label="Go to the new pane" variant="primary" onPress={() => launch.finish(launch.opened ?? undefined)} />;
  // the NewAsk board: the question is the sheet's title, "New tab" under it
  const asking = !!host && online && canOperate(host) && !closed && startPane !== null && !!launch.ask;
  const title = mode === "split" ? "Split this tab" : "New tab";
  const note = !host || !online || !canOperate(host) || (!closed && startPane === null);

  return (
    <SheetFrame
      board="new"
      // a sheet that only says why (offline, view only, no tab) is as tall as its words
      fit={note || launch.opened !== null || asking}
      title={asking ? confirmTitle(launch.ask!, name) : title}
      subtitle={asking ? title : note || closed ? (name ? `${name}${online ? "" : " · offline"}` : "Computer not found") : undefined}
      onClose={launch.close}
      // R3: a question has Cancel / Run, never a Done beside them
      done={!asking}
      footer={footer}
      bodyStyle={asking ? styles.askBody : undefined}
    >
      {body}
      {launch.error ? <ErrorText style={styles.error}>{launch.error}</ErrorText> : null}
    </SheetFrame>
  );
}

/**
 * A Start tile (the New tab render): the program's mark in a 40 pt circle, its name and its line;
 * the chosen one on the accent's tint, outlined in the accent. A tap chooses it; Open starts it.
 */
function ProgramTile({ program, line, selected, disabled, onPress }: { program: Program; line: string; selected: boolean; disabled: boolean; onPress: () => void }) {
  const styles = useStyles();
  // the accessibility sizes: one tile a row, its name and line wrap
  const stacked = useStacked();
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityLabel={spokenLabel(program.title, line)}
      accessibilityState={{ checked: selected, disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [styles.tile, stacked && styles.tileStacked, selected && styles.tileOn, pressed && styles.pressed, disabled && styles.disabled]}
    >
      <Tile agent={program.id === "claude"} program={program.command} size={40} radius={20} promptSize={14} logoSize={20} />
      <View style={styles.tileText}>
        <Text style={[styles.tileTitle, selected && styles.tileTitleOn]} numberOfLines={stacked ? 2 : 1}>
          {program.title}
        </Text>
        <Text style={[styles.tileLine, selected && styles.tileLineOn]} numberOfLines={stacked ? 3 : 2}>
          {line}
        </Text>
      </View>
    </Pressable>
  );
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
      <Text style={styles.askNote}>Shown because Settings › Ask before running is on. It is typed in the new shell.</Text>
    </View>
  );
}

/** ConfirmProgram's Run over Cancel (R3, as Run this? has them), for the sheet's foot. Run goes on to Face ID if that is on too. */
export function ConfirmProgramButtons({ busy, onRun, onCancel }: { busy: boolean; onRun: () => void; onCancel: () => void }) {
  return (
    <SheetButtons column>
      <Button label="Run" variant="primary" disabled={busy} onPress={onRun} />
      <Button label="Cancel" disabled={busy} onPress={onCancel} />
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
  pressed: { opacity: 0.75 },
  disabled: { opacity: 0.4 },
  // the tiles two to a row, 8 apart: R13's 14 pt cards, 14 in, the mark over the name and its line
  tiles: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  tile: { flexBasis: "47%", flexGrow: 1, minHeight: 128, padding: 14, gap: 12, backgroundColor: colors.surface, borderRadius: radius.card, borderWidth: 2, borderColor: "transparent" },
  tileStacked: { flexBasis: "100%" },
  // the chosen tile: the accent's tint, outlined in the accent (state, not a second primary)
  tileOn: { backgroundColor: colors.tints.selected, borderColor: colors.accent },
  tileText: { gap: 4 },
  tileTitle: { fontFamily: ui(500), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  tileTitleOn: { color: colors.accent },
  tileLine: { fontFamily: mono, color: colors.textMuted, fontSize: 12, lineHeight: 16 },
  tileLineOn: { color: colors.accent },
  // a folder row: 44 pt, 14 in, the folder 12 before the path, the ✓ at the end
  folder: { minHeight: 44, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14 },
  folderText: { flex: 1, minWidth: 0, fontFamily: mono, color: colors.textBright, fontSize: 13.5 },
  folderOn: { color: colors.accent },
  browse: { flex: 1, fontFamily: ui(500), color: colors.textBright, fontSize: 15 },
  // the NewAsk board: the command card 12 pt from the sheet's edges (the surface, 12 in), the note 20 in, 12.5
  askBody: { paddingHorizontal: 12 },
  confirm: { gap: 10 },
  askNote: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 8 },
  command: { borderRadius: radius.field, backgroundColor: colors.surface, padding: 12 },
  commandText: { fontFamily: mono, color: colors.textBright, fontSize: 13.5, lineHeight: 20 },
  // `note(..., pad="4px 20px 10px", size=14.5)`
  sheetNote: { paddingHorizontal: 4, paddingTop: 4 },
  sheetNoteText: { fontFamily: ui(400), color: colors.text, fontSize: 14.5, lineHeight: 21 },
  sheetNoteError: { color: colors.error },
  error: { paddingHorizontal: 4 },
}));
