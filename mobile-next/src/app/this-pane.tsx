import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useState } from "react";
import { AccessibilityInfo, Text, View } from "react-native";
import { accountsValue } from "@/aiLimits";
import { canTunnel, hasFeature, type HostView } from "@/fleet";
import { runningProgram } from "@/now";
import { askPaneSearch } from "@/paneView";
import { chipItems, paneRow, sheetChips, type ChipOpen } from "@/promptChips";
import { useApp, useLock } from "@/runtime";
import { findPane, tabTitle } from "@/topology";
import { tunnelAvailable } from "@/tunnel";
import { paneUsageValue } from "@/usage";
import { AiLimitsSheet } from "@/ui/AiLimitsSheet";
import { ChipSheet } from "@/ui/ChipSheet";
import { ConnectionPage } from "@/ui/ConnectionPage";
import { spokenLabel } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { ErrorText } from "@/ui/Notice";
import { NavRow, RowCard, RowGlyph, RowStack, SwitchRow } from "@/ui/Rows";
import { SheetFrame } from "@/ui/SheetFrame";
import { TextSizeMenu } from "@/ui/TextSizeMenu";
import { useAiLimits } from "@/ui/useAiLimits";
import { useHostNotifications } from "@/ui/useHostNotifications";
import { useUsage } from "@/ui/useUsage";
import { font, makeStyles, useColors } from "@/ui/theme";

/**
 * This Pane (Stitch top-bar-this-pane), opened by the top bar's "+N" and the ⋯ menu's This pane
 * row: every chip of the pane as a row (Folder, Branch, Changes, then Pull request, Python, Docker,
 * Time on tab…), its name on the left and its value at the end (R9), and
 * what its programs use (Memory and CPU: the list of every tab), and the computer's AI limits; then
 * the computer (Connection, a local page, All tabs) and Find; then the view's settings
 * (Notifications: the whole computer's, Text size). New tab, Split and Close live in the ⋯ menu
 * (one action, one control). A chip, AI Limits and Connection open in this same sheet (the
 * HigSheetNew board), with ‹ back to its list; ✕ closes it from any of them. Rows from edge to edge (Rows.tsx), ✕ at the top right (R2). params:
 * `key`, `pane`; `screen` "1" while the pane shows its terminal.
 */
export default function ThisPaneScreen() {
  const router = useRouter();
  const { key, pane, screen } = useLocalSearchParams<{ key: string; pane: string; screen?: string }>();
  const [page, setPage] = useState<Page | null>(null);
  const back = () => setPage(null);
  if (page?.at === "chip") return <ChipSheet hostKey={key} paneId={Number(pane)} menu={page.menu} onBack={back} />;
  if (page?.at === "limits") return <AiLimitsSheet hostKey={key} onBack={back} />;
  if (page?.at === "connection") {
    return <ConnectionPage hostKey={key} paneId={Number(pane)} view={screen === "1" ? "screen" : "blocks"} sheet={{ onBack: back, onClose: () => router.back() }} />;
  }
  return <PaneRows open={setPage} />;
}

/** A page of the sheet over its list. */
type Page = { at: "chip"; menu: ChipOpen } | { at: "limits" } | { at: "connection" };

/** The sheet's own list. */
function PaneRows({ open }: { open: (p: Page) => void }) {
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
  const measures = !!loc && host?.conn.status === "open" && hasFeature(host, "usage");
  const usage = useUsage(key, measures);
  const used = measures ? paneUsageValue(loc.pane, usage.now) : null;
  const limited = host?.conn.status === "open" && hasFeature(host, "ai-limits");
  const limits = useAiLimits(key, limited);
  const accounts = limited ? accountsValue(limits.accounts) : null;
  const program = loc ? runningProgram(loc.pane) : null;
  const subtitle = [loc ? tabTitle(loc.tab) : "Closed", program, hostName].filter((t) => !!t).join(" · ");
  // the pane shows its terminal (it does but for a closed pane): Connection says so, Text size shows
  const fullScreen = screen === "1";
  const notifOn = host?.record.notifications !== false;
  const alerts = useHostNotifications(key, setError, (on) =>
    AccessibilityInfo.announceForAccessibility(on ? "Notifications on for this computer" : "Notifications off for this computer"),
  );
  // Tabs and Memory and CPU take this one's place: they lead to a tab (or back to the pane), not back here
  const to = (pathname: string, params: Record<string, string>) => router.replace({ pathname, params } as never);
  // a local page's sheet opens over this one, and leads back to it
  const over = (pathname: string, params: Record<string, string>) => router.push({ pathname, params } as never);

  return (
    <SheetFrame board="thisPane" fit title="This Pane" subtitle={subtitle} onClose={() => router.back()} bodyStyle={styles.body}>
      {chips.length > 0 || used !== null || accounts !== null ? (
        <RowStack>
          {chips.map((c) => {
            const row = paneRow(c);
            return (
              <RowCard key={c.id}>
                <NavRow
                  leading={<RowGlyph name={c.icon} />}
                  // Stitch top-bar-this-pane: the chip's name, its value at the end in JetBrains Mono (R9)
                  label={c.name}
                  value={row.value}
                  monoValue
                  path={c.id === "cwd"}
                  accessibilityLabel={c.spoken}
                  onPress={c.opens ? () => open({ at: "chip", menu: c.opens! }) : undefined}
                />
              </RowCard>
            );
          })}
          {used !== null ? (
            <RowCard>
              <NavRow
                leading={<RowGlyph name="chip" />}
                label="Memory and CPU"
                value={used}
                monoValue
                accessibilityLabel={used === "…" ? "Memory and CPU" : spokenLabel("Memory and CPU", ...used.split(" · "))}
                hint="Shows what every tab uses"
                onPress={() => to("/usage", { key, pane: String(paneId) })}
              />
            </RowCard>
          ) : null}
          {accounts !== null ? (
            <RowCard>
              <NavRow
                leading={<RowGlyph name="gauge" />}
                label="AI Limits"
                value={accounts}
                monoValue
                accessibilityLabel={accounts === "…" ? "AI Limits" : spokenLabel("AI Limits", accounts === "None" ? "no accounts" : accounts)}
                hint="Shows each account's limits"
                onPress={() => open({ at: "limits" })}
              />
            </RowCard>
          ) : null}
        </RowStack>
      ) : null}
      {/* the computer: how it is reached, its local pages, every computer's tabs; this pane's search */}
      <RowStack>
        {host ? (
          <RowCard>
            <NavRow
              leading={<RowGlyph name="wifi" />}
              label={hostName}
              detail="Connection"
              accessibilityLabel={spokenLabel(hostName, "Connection", CONN_WORD[host.conn.status])}
              // its state's dot and word before the ›: never the colour alone
              trailing={
                <View style={styles.state} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
                  <View style={[styles.dot, { backgroundColor: colors[hostDot(host)] }]} />
                  <Text style={styles.word}>{CONN_WORD[host.conn.status]}</Text>
                </View>
              }
              onPress={() => open({ at: "connection" })}
            />
          </RowCard>
        ) : null}
        {host && canTunnel(host) && tunnelAvailable ? (
          <RowCard>
            <NavRow leading={<RowGlyph name="globe" />} label="Open a Local Page" detail="A localhost port, in the browser" onPress={() => over("/local-page", { key })} />
          </RowCard>
        ) : null}
        <RowCard>
          <NavRow leading={<RowGlyph name="grid" />} label="Tabs" detail="Every tab on this computer" onPress={() => to("/tabs", { key, pane: String(paneId) })} />
        </RowCard>
        {loc ? (
          <RowCard>
            {/* opens Find on the pane, as the top bar's Find does */}
            <NavRow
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
          <SwitchRow label="Notifications" detail={`For all of ${hostName}`} value={notifOn} disabled={alerts.saving || !host} onChange={(on) => alerts.change(on)} />
        </RowCard>
        {loc && fullScreen ? (
          <RowCard>
            <TextSizeMenu />
          </RowCard>
        ) : null}
      </RowStack>
      {error ? <ErrorText>{error}</ErrorText> : null}
    </SheetFrame>
  );
}

/** The computer's state in a word, beside its dot. */
const CONN_WORD: Record<HostView["conn"]["status"], string> = { open: "Connected", connecting: "Connecting", idle: "Connecting", closed: "Offline", offline: "Offline", failed: "Offline" };

const useStyles = makeStyles((colors) => ({
  body: { gap: 20 },
  state: { flexDirection: "row", alignItems: "center", gap: 6 },
  word: { ...font.bodySmall, color: colors.textMuted },
  // the computer's 8 pt status dot
  dot: { width: 8, height: 8, borderRadius: 4 },
}));
