import { useLocalSearchParams, useRouter } from "expo-router";
import { memo, useEffect, useState } from "react";
import { ScrollView, Text, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { diffRows, type DiffRow } from "@/chips";
import type { DiffMsg } from "@/protocol/types";
import { fleet, useLock } from "@/runtime";
import { diffRowSpoken, FILE_STATUS } from "@/ui/diffSpoken";
import { ErrorText, WarningText } from "@/ui/Notice";
import { spokenLabel } from "@/ui/format";
import { SheetHeader } from "@/ui/SheetHeader";
import { WaitCursor } from "@/ui/StatusMark";
import { font, makeStyles, useColors } from "@/ui/theme";

const capital = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);

/**
 * One diff line: a hunk header in the accent, or the line's number in the
 * file (`width` digits wide), its sign and its text; an added line green on the green wash, a
 * removed one red on the red wash.
 */
const Line = memo(function Line({ row, width }: { row: DiffRow; width: number }) {
  const styles = useStyles();
  if (row.kind === "@")
    return (
      <Text style={[styles.code, styles.hunk]} numberOfLines={1}>
        {row.text}
      </Text>
    );
  const added = row.kind === "+";
  const removed = row.kind === "-";
  return (
    <View style={[styles.line, added && styles.added, removed && styles.removed]} accessible accessibilityLabel={diffRowSpoken(row)}>
      <Text style={[styles.num, { width: width * 7.8 + 8 }]}>{row.num ?? ""}</Text>
      <Text style={[styles.code, added && styles.addedText, removed && styles.removedText]}>
        {added ? "+ " : removed ? "- " : "  "}
        {row.text === "" ? " " : row.text}
      </Text>
    </View>
  );
});

/** Nothing to draw : one line, centred in the sheet. */
function Empty({ children }: { children: string }) {
  const styles = useStyles();
  return (
    <View style={styles.empty} accessible accessibilityRole="text">
      <Text style={styles.emptyText}>{children}</Text>
    </View>
  );
}

/**
 * A changed file's diff (a binary one and a mode change say so),
 * read-only, drilled down from Changes: ‹ back to it, ✕ closes both. The path, its counts
 * under it; the hunks with line numbers, added lines green on a green wash and removed ones red on a
 * red one, scrolling both ways. A cut diff says so first, in amber.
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

  const hidden = lock.covered || lock.locked;
  const word = spokenLabel(capital(FILE_STATUS[p.status ?? ""] ?? ""), staged ? "staged" : "not staged");
  const rows = diff ? diffRows(diff.lines) : [];
  const digits = String(rows.reduce((n, r) => Math.max(n, r.num ?? 0), 0)).length;
  return (
    // One vertical scroll view for the whole sheet: a native sheet takes its first scroll view
    // over as its own, so the header is its first child, held at the top (sticky): Back and ✕
    // stay in reach through a 500-line diff.
    <ScrollView
      stickyHeaderIndices={[0]}
      style={[styles.fill, { paddingLeft: insets.left, paddingRight: insets.right }, hidden && styles.hidden]}
      contentContainerStyle={styles.content}
      accessibilityElementsHidden={hidden}
      importantForAccessibility={hidden ? "no-hide-descendants" : "auto"}
    >
      <View style={styles.head}>
        <SheetHeader
          title={p.path ?? ""}
          titleMono
          subtitleMono
          subtitle={
            // counts when the change has lines; a binary one (+0 −0) says its status instead
            p.added !== undefined && Number(p.added) + Number(p.removed ?? 0) > 0 ? (
              <>
                <Text style={[styles.count, { color: colors.success }]}>+{p.added}</Text> <Text style={[styles.count, { color: colors.error }]}>−{p.removed}</Text>
              </>
            ) : (
              word
            )
          }
          onBack={() => router.back()}
          // ✕: this sheet and Changes under it close together (back to the pane, or This pane)
          onClose={() => (router.canDismiss() ? router.dismiss(2) : router.back())}
        />
      </View>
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
                {rows.map((r, i) => (
                  <Line key={i} row={r} width={digits} />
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
  // the held header covers the lines scrolling under it
  head: { backgroundColor: colors.sheet },
  hidden: { opacity: 0 },
  pane: { flexGrow: 1, backgroundColor: colors.chrome, borderTopWidth: 1, borderTopColor: colors.hairline },
  notice: { margin: 20 },
  loading: { paddingVertical: 30, alignItems: "center" },
  empty: { flexGrow: 1, minHeight: 240, alignItems: "center", justifyContent: "center", paddingHorizontal: 40 },
  emptyText: { ...font.name, color: colors.textBright, textAlign: "center" },
  // the amber line over the lines
  cut: { paddingVertical: 8, paddingHorizontal: 20 },
  // 12 in; the sign is the line's first column, then a space
  line: { flexDirection: "row", paddingHorizontal: 12 },
  added: { backgroundColor: colors.tints.diffAdded },
  removed: { backgroundColor: colors.tints.diffRemoved },
  // the line's number: muted, right-aligned, 8 pt before the sign
  num: { ...font.mono, color: colors.textMuted, textAlign: "right", paddingRight: 8 },
  code: { ...font.mono, color: colors.fg },
  addedText: { color: colors.success },
  count: { ...font.mono },
  removedText: { color: colors.error },
  // a hunk's header: the accent on a raised strip
  hunk: { color: colors.accent, backgroundColor: colors.surface, marginTop: 8, paddingVertical: 4, paddingHorizontal: 12 },
}));
