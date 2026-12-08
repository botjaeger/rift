import { useLocalSearchParams, useRouter } from "expo-router";
import { memo, useEffect, useState } from "react";
import { ScrollView, Text, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { splitPath } from "@/chips";
import type { DiffLine, DiffMsg } from "@/protocol/types";
import { fleet, useLock } from "@/runtime";
import { ErrorText, WarningText } from "@/ui/Notice";
import { SheetHeader } from "@/ui/SheetHeader";
import { WaitCursor } from "@/ui/StatusMark";
import { mono, radius, ui, makeStyles, useColors } from "@/ui/theme";

const STATUS_WORD: Record<string, string> = {
  M: "Modified",
  A: "Added",
  D: "Deleted",
  R: "Renamed",
  C: "Copied",
  T: "Type changed",
  "?": "Untracked",
  U: "Conflicted",
};

/**
 * One diff line (the Diff board's `.out`): a hunk header strip in the accent, or a line whose
 * first column is its sign (+, -, or a space), on the review panel's washes.
 */
const Line = memo(function Line({ line }: { line: DiffLine }) {
  const styles = useStyles();
  const [kind, text] = line;
  if (kind === "@")
    return (
      <Text style={[styles.code, styles.hunk]} numberOfLines={1}>
        {text}
      </Text>
    );
  const added = kind === "+";
  const removed = kind === "-";
  return (
    <View style={[styles.line, added && styles.added, removed && styles.removed]}>
      <Text style={styles.mark}>{added ? "+" : removed ? "-" : " "}</Text>
      <Text style={styles.code}>{text === "" ? " " : text}</Text>
    </View>
  );
});

/** Nothing to draw (the boards' `empty`): one line, Geist 600 16, centred in the sheet. */
function Empty({ children }: { children: string }) {
  const styles = useStyles();
  return (
    <View style={styles.empty} accessible accessibilityRole="text">
      <Text style={styles.emptyText}>{children}</Text>
    </View>
  );
}

/**
 * A changed file's diff (the Diff, DiffBinary, DiffModeOnly and DiffCut boards), read-only: the
 * desktop code review panel's hunks, added lines on a green wash and removed ones on a red one (no
 * coloured edge bar), scrolling both ways. A cut diff says so first, in amber.
 */
export default function DiffScreen() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const { width } = useWindowDimensions();
  const lock = useLock();
  const p = useLocalSearchParams<{ key: string; pane: string; path: string; staged: string; status?: string; added?: string; removed?: string }>();
  const staged = p.staged === "1";
  const [diff, setDiff] = useState<DiffMsg | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (lock.locked) router.back();
  }, [lock.locked, router]);

  useEffect(() => {
    let live = true;
    void fleet.fileDiff(p.key, Number(p.pane), p.path, staged).then((r) => {
      if (!live) return;
      if (r.ok) setDiff(r.msg);
      else setError(r.message);
    });
    return () => {
      live = false;
    };
  }, [p.key, p.pane, p.path, staged]);

  const { name, folder } = splitPath(p.path ?? "");
  const hidden = lock.covered || lock.locked;
  const meta = [folder || null, STATUS_WORD[p.status ?? ""] ?? null, staged ? "staged" : "not staged"].filter(Boolean).join(" · ");
  return (
    // One vertical scroll view for the whole sheet: a native sheet takes its first scroll view
    // over as its own, so the header scrolls with the lines instead of sitting above them.
    <ScrollView
      style={[styles.fill, hidden && styles.hidden]}
      contentContainerStyle={styles.content}
      accessibilityElementsHidden={hidden}
      importantForAccessibility={hidden ? "no-hide-descendants" : "auto"}
    >
      <SheetHeader
        title={name}
        titleMono
        subtitle={meta}
        onClose={() => router.back()}
        accessory={
          p.added !== undefined ? (
            <Text style={styles.pill} accessibilityLabel={`${p.added} added, ${p.removed} removed`}>
              <Text style={{ color: colors.success }}>+{p.added}</Text> <Text style={{ color: colors.error }}>−{p.removed}</Text>
            </Text>
          ) : null
        }
      />
      <View style={[styles.pane, { paddingBottom: insets.bottom + 24 }]}>
        {error ? <ErrorText style={styles.notice}>{error}</ErrorText> : null}
        {!diff && !error ? (
          <View style={styles.loading} accessible accessibilityLabel="Loading the diff">
            <WaitCursor color={colors.accent} />
          </View>
        ) : null}
        {diff?.binary ? <Empty>A binary file: no lines to show.</Empty> : null}
        {diff && !diff.binary && diff.lines.length === 0 ? <Empty>No lines changed (a mode or rename only).</Empty> : null}
        {diff && diff.lines.length > 0 ? (
          <>
            {diff.truncated ? (
              <WarningText style={styles.cut}>The diff is cut here: the phone shows 2,000 lines at most. The rest is on the computer.</WarningText>
            ) : null}
            <ScrollView horizontal accessibilityLabel="Diff, scrolls sideways">
              {/* at least the sheet's width, so a short line's wash reaches the edge */}
              <View style={{ minWidth: width }}>
                {diff.lines.map((l, i) => (
                  <Line key={i} line={l} />
                ))}
              </View>
            </ScrollView>
          </>
        ) : null}
      </View>
    </ScrollView>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.sheet },
  content: { flexGrow: 1 },
  hidden: { opacity: 0 },
  // the line counts beside the ✕: JetBrains Mono 12, 4 × 8 in, a line round them
  pill: {
    fontFamily: mono,
    fontSize: 12,
    paddingHorizontal: 8,
    paddingVertical: 4,
    borderRadius: radius.control,
    borderWidth: 1,
    borderColor: colors.hairline,
    overflow: "hidden",
  },
  pane: { flexGrow: 1, backgroundColor: colors.chrome, borderTopWidth: 1, borderTopColor: colors.hairline },
  notice: { margin: 12 },
  loading: { paddingVertical: 30, alignItems: "center" },
  empty: { flexGrow: 1, minHeight: 240, alignItems: "center", justifyContent: "center", paddingHorizontal: 40 },
  emptyText: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 22, textAlign: "center" },
  // the DiffCut board's amber line over the lines: 8 over and under, 12 in
  cut: { paddingVertical: 8, paddingHorizontal: 12 },
  // `.out`: 12 in, JetBrains Mono 12 at 1.55; the sign is the line's first column, then a space
  line: { flexDirection: "row", paddingHorizontal: 12 },
  added: { backgroundColor: colors.tints.diffAdded },
  removed: { backgroundColor: colors.tints.diffRemoved },
  mark: { fontFamily: mono, width: 14.4, color: colors.fg, fontSize: 12, lineHeight: 18.6 },
  code: { fontFamily: mono, color: colors.fg, fontSize: 12, lineHeight: 18.6 },
  // a hunk's header: the accent on a raised strip, 6 pt over it, 3 in it, 12 in
  hunk: { color: colors.accent, backgroundColor: colors.surface, marginTop: 6, paddingVertical: 3, paddingHorizontal: 12 },
}));
