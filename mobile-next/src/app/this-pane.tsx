import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useState } from "react";
import { AccessibilityInfo, View } from "react-native";
import { canTunnel, hasFeature } from "@/fleet";
import { runningProgram } from "@/now";
import { askPaneSearch } from "@/paneView";
import { chipItems, paneRow, sheetChips } from "@/promptChips";
import { useApp, useLock } from "@/runtime";
import { findPane, tabTitle } from "@/topology";
import { tunnelAvailable } from "@/tunnel";
import { hostDot } from "@/ui/hostDot";
import { ErrorText } from "@/ui/Notice";
import { NavRow, RowCard, RowGlyph, RowStack, SwitchRow } from "@/ui/Rows";
import { SheetFrame } from "@/ui/SheetFrame";
import { TextSizeMenu } from "@/ui/TextSizeMenu";
import { useHostNotifications } from "@/ui/useHostNotifications";
import { makeStyles, useColors } from "@/ui/theme";

/**
 * This pane (Stitch top-bar-this-pane), opened by the top bar's "+N" and the ⋯ menu's This pane
 * row: every chip of the pane as a row (Folder, Branch, Changes, then Pull request, Python, Docker,
 * Time on tab…), its name on the left and its value at the end (R9), each opening its sheet; then
 * the computer (Connection, a local page, All tabs) and Find; then the view's settings
 * (Notifications: the whole computer's, Text size). New tab, Split and Close live in the ⋯ menu
 * (one action, one control). Each row its own card (R13), Done at the top right (R2). params:
 * `key`, `pane`; `screen` "1" while the pane shows its terminal.
 */
export default function ThisPaneScreen() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const { key, pane: paneParam, screen } = useLocalSearchParams<{ key: string; pane: string; screen?: string }>();
  const paneId = Number(paneParam);
  const s = useApp();
  const lock = useLock();
  const [error, setError] = useState<string | null>(null);

  // Presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (lock.locked) router.back();
  }, [lock.locked, router]);

  const host = s.hosts.find((h) => h.record.key === key);
  const loc = host ? findPane(host.windows, paneId) : null;
  const state = s.pane?.host === key && s.pane.paneId === paneId ? s.pane.state : null;
  const hostName = host?.record.name ?? "this computer";
  const chips = sheetChips(
    chipItems(loc?.pane ?? null, state, {
      git: hasFeature(host, "git"),
      menus: hasFeature(host, "chips"),
      promptChips: hasFeature(host, "prompt_chips"),
    }),
  );
  const program = loc ? runningProgram(loc.pane) : null;
  const subtitle = [loc ? tabTitle(loc.tab) : "Closed", program, hostName].filter((t) => !!t).join(" · ");
  // the pane shows its terminal (it does but for a closed pane): Connection says so, Text size shows
  const fullScreen = screen === "1";
  const notifOn = host?.record.notifications !== false;
  const alerts = useHostNotifications(key, setError, (on) =>
    AccessibilityInfo.announceForAccessibility(on ? "Notifications on for this computer" : "Notifications off for this computer"),
  );
  // All tabs takes this one's place: it leads to a tab (or back to the pane), not back here
  const to = (pathname: string, params: Record<string, string>) => router.replace({ pathname, params } as never);
  // every other sheet opens over this one: a chip's sheet (Folder, Branch, Changes, Time on tab),
  // Connection, Open a local page. Done, a swipe or its action (cd, a checkout) lead back to This pane
  const over = (pathname: string, params: Record<string, string>) => router.push({ pathname, params } as never);

  return (
    <SheetFrame board="thisPane" fit title="This pane" subtitle={subtitle} onClose={() => router.back()} bodyStyle={styles.body}>
      {chips.length > 0 ? (
        <RowStack>
          {chips.map((c) => {
            const row = paneRow(c);
            return (
              <RowCard key={c.id}>
                <NavRow
                  first
                  leading={<RowGlyph name={c.icon} />}
                  // Stitch top-bar-this-pane: the chip's name, its value at the end in JetBrains Mono (R9)
                  label={c.name}
                  value={row.value}
                  monoValue
                  path={c.id === "cwd"}
                  accessibilityLabel={c.spoken}
                  onPress={c.opens ? () => over("/chips", { key, pane: String(paneId), menu: c.opens! }) : undefined}
                />
              </RowCard>
            );
          })}
        </RowStack>
      ) : null}
      {/* the computer: how it is reached, its local pages, every computer's tabs; this pane's search */}
      <RowStack>
        {host ? (
          <RowCard>
            <NavRow
              first
              leading={<RowGlyph name="wifi" />}
              label={hostName}
              detail="Connection · how it is reached"
              // its state's dot before the ›, as row 1 shows it
              trailing={<View style={[styles.dot, { backgroundColor: colors[hostDot(host)] }]} importantForAccessibility="no" accessibilityElementsHidden />}
              onPress={() => over("/connection", { key, pane: String(paneId), view: fullScreen ? "screen" : "blocks" })}
            />
          </RowCard>
        ) : null}
        {host && canTunnel(host) && tunnelAvailable ? (
          <RowCard>
            <NavRow first leading={<RowGlyph name="globe" />} label="Open a local page" detail="A localhost port, in the browser" onPress={() => over("/local-page", { key })} />
          </RowCard>
        ) : null}
        <RowCard>
          <NavRow first leading={<RowGlyph name="grid" />} label="Tabs" detail="Every tab on this computer" onPress={() => to("/tabs", { key, pane: String(paneId) })} />
        </RowCard>
        {loc ? (
          <RowCard>
            {/* opens Find on the pane, as the top bar's Find does */}
            <NavRow
              first
              leading={<RowGlyph name="search" />}
              label="Find"
              hint="Finds words in this pane's output"
              onPress={() => {
                askPaneSearch(key, paneId);
                router.back();
              }}
            />
          </RowCard>
        ) : null}
      </RowStack>
      <RowStack>
        <RowCard>
          <SwitchRow first label="Notifications" detail={`For all of ${hostName}`} value={notifOn} disabled={alerts.saving || !host} onChange={(on) => alerts.change(on)} />
        </RowCard>
        {loc && fullScreen ? (
          <RowCard>
            <TextSizeMenu first />
          </RowCard>
        ) : null}
      </RowStack>
      {error ? <ErrorText>{error}</ErrorText> : null}
    </SheetFrame>
  );
}

// R13: 16 pt margins, rows 8 apart, groups 24 apart
const useStyles = makeStyles(() => ({
  body: { paddingHorizontal: 16, gap: 24 },
  // the computer's 8 pt status dot
  dot: { width: 8, height: 8, borderRadius: 4 },
}));
