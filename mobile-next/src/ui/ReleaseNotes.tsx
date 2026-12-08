import { Fragment } from "react";
import { Text, View } from "react-native";
import { releaseKey, releaseName, type Release } from "@/changelog";
import { mono, ui, makeStyles, useColors, type Palette } from "./theme";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** The release's day as the boards write it: `2026-11-07` → `7 Nov` (the year is left out). */
export function releaseDay(date: string): string {
  const [y, m, d] = date.split("-").map(Number);
  if (!y || !m || !d || m > 12) return date;
  return `${d} ${MONTHS[m - 1]}`;
}

/** `0.8.0 · update 2 · 7 Nov`: a release as the What's new sheet names it. */
export const releaseLabel = (r: Release) => `${releaseName(r)} · ${releaseDay(r.date)}`;

/** A group's color, as in Rift's What's New: meaning, not decoration. */
function groupColor(title: string, colors: Palette): string {
  switch (title.toLowerCase()) {
    case "new":
    case "added":
      return colors.accent;
    case "improved":
    case "changed":
      return colors.success;
    case "fixed":
      return colors.warning;
    default:
      return colors.textMuted;
  }
}

/**
 * Releases as the WhatsNew sheet and page lay them out: the first one's summary in the body's
 * text, then its groups, each titled in JetBrains Mono 11 in its colour, each item a line 14/20
 * led by a • in that colour, its title bright; a rule, then every older release by name ("0.10.0
 * · update 5", its day muted) and its notes in the softer text. `named` also names the first
 * release (the sheet names it in its header's subtitle instead).
 */
export function ReleaseList({ releases, named }: { releases: readonly Release[]; named: boolean }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View>
      {releases.map((r, i) => (
        <Fragment key={releaseKey(r.version, r.update)}>
          {i > 0 ? <View style={styles.rule} /> : null}
          {i > 0 || named ? (
            <Text style={[styles.name, i === 0 && styles.firstName]} accessibilityRole="header">
              {releaseName(r)} <Text style={styles.day}>· {releaseDay(r.date)}</Text>
            </Text>
          ) : null}
          {r.summary ? <Text style={i === 0 ? styles.summary : styles.olderSummary}>{r.summary}</Text> : null}
          {r.groups.map((g, gi) => {
            const color = groupColor(g.title, colors);
            return (
              // by place: a release can list a group title twice (two "Improved")
              <Fragment key={`${gi}:${g.title}`}>
                <Text style={[styles.groupTitle, { color }]} accessibilityRole="header">
                  {g.title}
                </Text>
                {g.items.map((it, ii) => (
                  <View key={`${ii}:${it.title}`} style={styles.item} accessible accessibilityLabel={`${it.title} — ${it.text}`}>
                    <Text style={[styles.bullet, { color }]}>•</Text>
                    <Text style={styles.itemText}>
                      <Text style={styles.itemTitle}>{it.title}</Text> — {it.text}
                    </Text>
                  </View>
                ))}
              </Fragment>
            );
          })}
        </Fragment>
      ))}
    </View>
  );
}

// The board's REL: the summary 14.5/1.5, a group title 14 over and 8 under, items 10 apart, the
// rule 16 under the last item and 12 over the next name, an older summary 6 under its name.
const useStyles = makeStyles((colors) => ({
  rule: { height: 1, backgroundColor: colors.soft, marginTop: 6, marginBottom: 12 },
  name: { fontFamily: ui(600), color: colors.textBright, fontSize: 14.5, lineHeight: 21 },
  firstName: { marginBottom: 6 },
  day: { fontFamily: ui(400), color: colors.textMuted },
  summary: { fontFamily: ui(400), color: colors.text, fontSize: 14.5, lineHeight: 22 },
  olderSummary: { fontFamily: ui(400), color: colors.textSoft, fontSize: 14, lineHeight: 21, marginTop: 6 },
  groupTitle: { fontFamily: mono, fontSize: 11, lineHeight: 14, letterSpacing: 0.66, textTransform: "uppercase", marginTop: 14, marginBottom: 8 },
  item: { flexDirection: "row", gap: 10, marginBottom: 10 },
  bullet: { fontFamily: ui(400), fontSize: 14, lineHeight: 20, marginTop: 1 },
  itemText: { flex: 1, fontFamily: ui(400), color: colors.textSoft, fontSize: 14, lineHeight: 20 },
  itemTitle: { fontFamily: ui(600), color: colors.textBright },
}));
