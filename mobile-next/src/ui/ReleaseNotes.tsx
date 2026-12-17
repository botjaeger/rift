import { Text, View } from "react-native";
import { releaseKey, releaseName, type Release } from "@/changelog";
import { MONTHS } from "@/months";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, font, makeStyles, useColors } from "./theme";

/** The release's day as the app writes it: `2026-11-07` → `Nov 7` (the year is left out). */
export function releaseDay(date: string): string {
  const [y, m, d] = date.split("-").map(Number);
  if (!y || !m || !d || m > 12) return date;
  return `${MONTHS[m - 1]} ${d}`;
}

/** `0.8.0 · update 2 · Nov 7`: a release as the What's new sheet names it. */
export const releaseLabel = (r: Release) => [releaseName(r), releaseDay(r.date)].filter(Boolean).join(" · ");

/** A kind of change's icon and colour; any other heading is drawn as an improvement. */
const KINDS: Record<string, { icon: IconName; color: "accent" | "success" | "textMuted" }> = {
  New: { icon: "sparkle", color: "accent" },
  Improved: { icon: "improved", color: "success" },
  Fixed: { icon: "bug", color: "textMuted" },
};

/** A release's groups with each title once (a release can list "Improved" twice). */
function kinds(groups: Release["groups"]): Release["groups"] {
  const out = new Map<string, Release["groups"][number]>();
  for (const g of groups) out.set(g.title, { title: g.title, items: [...(out.get(g.title)?.items ?? []), ...g.items] });
  return [...out.values()];
}

/**
 * Releases as About, What's new and Earlier versions list them: each one's name and day in muted
 * mono ("0.11.1 · Dec 13"), its summary, then its notes by kind (New, Improved, Fixed, each with its
 * icon), a title over its words. `named` false
 * leaves out the first one's name (the sheet's subtitle has it).
 */
export function ReleaseList({ releases, named }: { releases: readonly Release[]; named: boolean }) {
  const styles = useStyles();
  const colors = useColors();
  return (
    <View>
      {releases.map((r, i) => (
        // by place: two headings can carry one version (0.11.0 was built twice)
        <View key={`${i}:${releaseKey(r.version, r.update)}`}>
          {i > 0 || named ? (
            <Text style={styles.name} accessibilityRole="header">
              {releaseLabel(r)}
            </Text>
          ) : null}
          <View style={styles.notes}>
            {r.summary ? <Text style={styles.summary}>{r.summary}</Text> : null}
            {kinds(r.groups).map((g) => {
              const kind = KINDS[g.title] ?? KINDS.Improved!;
              return (
                <View key={g.title} style={styles.kind}>
                  <View style={styles.kindHead} accessible accessibilityRole="header" accessibilityLabel={g.title}>
                    <Icon name={kind.icon} size={20} color={colors[kind.color]} />
                    <Text style={[styles.kindText, { color: colors[kind.color] }]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                      {g.title}
                    </Text>
                  </View>
                  {g.items.map((it, ii) => (
                    <View key={`${ii}:${it.title}`} style={styles.item} accessible accessibilityLabel={`${g.title}: ${it.title} — ${it.text}`}>
                      <Text style={styles.itemTitle}>{it.title}</Text>
                      <Text style={styles.itemText}>{it.text}</Text>
                    </View>
                  ))}
                </View>
              );
            })}
          </View>
        </View>
      ))}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  name: { ...font.mono, color: colors.textMuted, marginTop: 28, marginBottom: 12 },
  notes: { gap: 20 },
  kind: { gap: 12 },
  kindHead: { flexDirection: "row", alignItems: "center", gap: 8 },
  kindText: { ...font.labelSmall },
  summary: { ...font.bodySmall, color: colors.textBright },
  item: { gap: 2 },
  itemTitle: { ...font.labelSmall, color: colors.textBright },
  itemText: { ...font.bodySmall, color: colors.textMuted },
}));
