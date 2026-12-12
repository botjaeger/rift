import { Fragment } from "react";
import { Text, View } from "react-native";
import { Icon, type IconName } from "./Icon";
import { releaseKey, releaseName, type Release } from "@/changelog";
import { MONTHS } from "@/months";
import { ui, makeStyles, useColors, type Palette } from "./theme";


/** The release's day as the boards write it: `2026-11-07` → `7 Nov` (the year is left out). */
export function releaseDay(date: string): string {
  const [y, m, d] = date.split("-").map(Number);
  if (!y || !m || !d || m > 12) return date;
  return `${d} ${MONTHS[m - 1]}`;
}

/** `0.8.0 · update 2 · 7 Nov`: a release as the What's new sheet names it. */
export const releaseLabel = (r: Release) => `${releaseName(r)} · ${releaseDay(r.date)}`;

/** A group's mark on its items' tiles, as in Rift's What's New: meaning, not decoration. */
function groupMark(title: string, colors: Palette): { icon: IconName; color: string } {
  switch (title.toLowerCase()) {
    case "new":
    case "added":
      return { icon: "add", color: colors.accent };
    case "improved":
    case "changed":
      return { icon: "bolt", color: colors.success };
    case "fixed":
      return { icon: "check", color: colors.warning };
    default:
      return { icon: "file", color: colors.textMuted };
  }
}

/**
 * Releases as the WhatsNew sheet and page lay them out (the Stitch What's new render): the first
 * one's summary in the body's text, then its groups, each under a sentence-case caption (R10), each
 * item its own flat card (R13: radius 14, 8 apart) led by a 32 pt tile with the group's mark in its
 * colour, the item's title 15 bright over its words 13 muted; a rule, then every older release by
 * name ("0.10.0 · update 5", its day muted) and its notes in the softer text. `named` also names the first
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
            const mark = groupMark(g.title, colors);
            return (
              // by place: a release can list a group title twice (two "Improved")
              <Fragment key={`${gi}:${g.title}`}>
                <Text style={styles.groupTitle} accessibilityRole="header">
                  {g.title}
                </Text>
                {g.items.map((it, ii) => (
                  <View key={`${ii}:${it.title}`} style={styles.item} accessible accessibilityLabel={`${it.title} — ${it.text}`}>
                    <View style={styles.tile}>
                      <Icon name={mark.icon} size={15} color={mark.color} />
                    </View>
                    <View style={styles.itemWords}>
                      <Text style={styles.itemTitle}>{it.title}</Text>
                      <Text style={styles.itemText}>{it.text}</Text>
                    </View>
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

// The Stitch What's new render: the summary 14.5/1.5, a caption 16 over and 8 under, each item a
// card on the surface (radius 14, 12 in, 8 apart), its tile 32 pt on the raised ground; the rule
// 8 under the last card and 12 over the next name, an older summary 6 under its name.
const useStyles = makeStyles((colors) => ({
  rule: { height: 1, backgroundColor: colors.soft, marginTop: 6, marginBottom: 12 },
  name: { fontFamily: ui(600), color: colors.textBright, fontSize: 14.5, lineHeight: 21 },
  firstName: { marginBottom: 6 },
  day: { fontFamily: ui(400), color: colors.textMuted },
  summary: { fontFamily: ui(400), color: colors.text, fontSize: 14.5, lineHeight: 22 },
  olderSummary: { fontFamily: ui(400), color: colors.textSoft, fontSize: 14, lineHeight: 21, marginTop: 6 },
  groupTitle: { fontFamily: ui(500), color: colors.textMuted, fontSize: 13, lineHeight: 17, marginTop: 16, marginBottom: 8, paddingHorizontal: 4 },
  item: { flexDirection: "row", alignItems: "center", gap: 12, padding: 12, marginBottom: 8, borderRadius: 14, backgroundColor: colors.surface },
  tile: { width: 32, height: 32, borderRadius: 8, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  itemWords: { flex: 1, gap: 2 },
  itemTitle: { fontFamily: ui(500), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  itemText: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17 },
}));
