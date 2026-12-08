import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useState } from "react";
import { AccessibilityInfo, Pressable, Text, View } from "react-native";
import { closeChoice } from "@/closing";
import { canClose, canTunnel, hasFeature, wrapsLines } from "@/fleet";
import { runningProgram } from "@/now";
import { askPaneSearch } from "@/paneView";
import { chipItems, paneRow } from "@/promptChips";
import { fleet, useApp, useLock } from "@/runtime";
import { findPane, tabTitle } from "@/topology";
import { tunnelAvailable } from "@/tunnel";
import { Button } from "@/ui/Button";
import { confirmChoice } from "@/ui/confirm";
import { hostDot } from "@/ui/hostDot";
import { Icon } from "@/ui/Icon";
import { canNewPane, canNewTab } from "@/ui/newTab";
import { ErrorText } from "@/ui/Notice";
import { CardBox, NavRow, RowIcon, SwitchRow } from "@/ui/Rows";
import { SheetFrame } from "@/ui/SheetFrame";
import { TextSizeMenu } from "@/ui/TextSizeMenu";
import { useClose } from "@/ui/useClose";
import { useHostNotifications } from "@/ui/useHostNotifications";
import { CONTROL_FONT_SCALE, makeStyles, ui, useColors } from "@/ui/theme";

/**
 * This pane (the UxThisPane board): everything about the pane in one sheet, opened by the dock's
 * ⋯ and a tap on the context line. On top what the pane is in (its prompt chips: the folder, the
 * branch, the changes, each opening its menu; then the computer: Connection, a local page, All
 * tabs), Search this pane, the view's settings (Wrap long lines over blocks, Text size over a
 * program's screen, Notifications: the whole computer's, as on its page), then Split, New tab and Close…, red and last, which
 * asks once. params: `key`, `pane`; `screen` "1" while the pane shows its screen, not blocks.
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
  const chips = chipItems(loc?.pane ?? null, state, {
    git: hasFeature(host, "git"),
    menus: hasFeature(host, "chips"),
    promptChips: hasFeature(host, "prompt_chips"),
  });
  const program = loc ? runningProgram(loc.pane) : null;
  const subtitle = [loc ? tabTitle(loc.tab) : "Closed", program, hostName].filter((t) => !!t).join(" · ");
  const fullScreen = screen === "1";
  const wrap = wrapsLines(s, key, paneId);
  const notifOn = host?.record.notifications !== false;
  const alerts = useHostNotifications(key, setError, (on) =>
    AccessibilityInfo.announceForAccessibility(on ? "Notifications on for this computer" : "Notifications off for this computer"),
  );
  const canSplit = !!host && !!loc && canNewPane(host, paneId);
  const canOpenTab = !!host && !!loc && canNewTab(host);
  const closeable = canClose(host) && !!loc;
  // asks once (its own question), then closes without useClose's: the sheet goes with the pane
  const onClose = useClose(key, paneId, setError, undefined, true);
  const close = () => {
    if (!loc) return;
    const ask = closeChoice(loc.tab, paneId, tabTitle(loc.tab));
    const kinds = ask.kinds.map((k) => ({ text: k === "tab" ? "Close tab" : "Close pane", value: k }));
    void confirmChoice(ask.title, ask.message, kinds).then((kind) => kind && onClose(paneId, kind, true));
  };
  // All tabs takes this one's place: it leads to a tab (or back to the pane), not back here
  const to = (pathname: string, params: Record<string, string>) => router.replace({ pathname, params } as never);
  // every other sheet opens over this one, as New does: a chip's menu (Folder, Branch, Changes, Time
  // on tab), Connection, Open a local page. ✕, a swipe or its action (cd, a checkout) lead back to This pane
  const over = (pathname: string, params: Record<string, string>) => router.push({ pathname, params } as never);
  // the New sheet over this one (`from: "sheet"`): once it starts the program, both sheets close
  const openNew = (mode: "tab" | "split") => router.push({ pathname: "/new", params: { key, pane: String(paneId), mode, from: "sheet" } });

  return (
    <SheetFrame board="thisPane" fit title="This pane" subtitle={subtitle} onClose={() => router.back()} bodyStyle={styles.body}>
      <CardBox>
        {chips.map((c, i) => {
          const row = paneRow(c);
          return (
            <NavRow
              key={c.id}
              first={i === 0}
              leading={<RowIcon name={c.icon} />}
              label={row.value}
              // the board's chip rows: the value in JetBrains Mono, the branch in green
              monoLabel
              labelColor={c.id === "git_branch" ? colors.success : undefined}
              labelPath={c.id === "cwd"}
              detail={row.caption}
              accessibilityLabel={c.spoken}
              onPress={c.opens ? () => over("/chips", { key, pane: String(paneId), menu: c.opens! }) : undefined}
            />
          );
        })}
        {/* the computer (the old computer menu): how it is reached, its local pages, every computer's tabs */}
        {host ? (
          <NavRow
            first={chips.length === 0}
            leading={<RowIcon name="wifi" />}
            label={hostName}
            detail="Connection · how it is reached"
            // the board's dot before the ›: the computer's state, as its header shows it
            trailing={<View style={[styles.dot, { backgroundColor: colors[hostDot(host)] }]} importantForAccessibility="no" accessibilityElementsHidden />}
            onPress={() => over("/connection", { key, pane: String(paneId), view: fullScreen ? "screen" : "blocks" })}
          />
        ) : null}
        {host && canTunnel(host) && tunnelAvailable ? (
          <NavRow leading={<RowIcon name="globe" />} label="Open a local page" detail="A localhost port, in the browser" onPress={() => over("/local-page", { key })} />
        ) : null}
        <NavRow first={!host && chips.length === 0} leading={<RowIcon name="grid" />} label="All tabs" detail="Every computer and its tabs" onPress={() => to("/tabs", { key, pane: String(paneId) })} />
      </CardBox>
      {loc ? (
        // the pane's search field opens on the pane, as it did from the ⋯ menu
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="Search this pane"
          accessibilityHint="Commands and output of this pane"
          hitSlop={2}
          onPress={() => {
            askPaneSearch(key, paneId);
            router.back();
          }}
          style={({ pressed }) => [styles.search, pressed && styles.pressed]}
        >
          <Icon name="search" size={15} color={colors.textMuted} />
          <Text style={styles.searchText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            Search this pane
          </Text>
        </Pressable>
      ) : null}
      <CardBox>
        {/* wrapping is the blocks'; a program's screen wraps its own lines and takes the text size instead */}
        {loc && !fullScreen ? (
          <SwitchRow
            first
            label="Wrap long lines"
            value={wrap}
            onChange={(on) => {
              fleet.setPaneWrap(key, paneId, on);
              AccessibilityInfo.announceForAccessibility(on ? "Wrapping long lines" : "Long lines scroll sideways");
            }}
          />
        ) : null}
        <SwitchRow
          first={!loc || fullScreen}
          label="Notifications"
          detail={`For all of ${hostName}`}
          value={notifOn}
          disabled={alerts.saving || !host}
          onChange={(on) => alerts.change(on)}
        />
        {loc && fullScreen ? <TextSizeMenu /> : null}
      </CardBox>
      {error ? <ErrorText>{error}</ErrorText> : null}
      {canSplit || canOpenTab || closeable ? (
        <View style={styles.actions}>
          {canSplit ? (
            <Button size="small" style={styles.action} icon={<Icon name="newPane" size={15} color={colors.text} />} label="Split" accessibilityHint="Another program beside this one" onPress={() => openNew("split")} />
          ) : null}
          {canOpenTab ? (
            <Button size="small" style={styles.action} icon={<Icon name="newTab" size={15} color={colors.text} />} label="New tab" accessibilityHint={`On ${hostName}`} onPress={() => openNew("tab")} />
          ) : null}
          {closeable ? <Button size="small" variant="destructive" style={styles.action} label="Close…" onPress={close} /> : null}
        </View>
      ) : null}
    </SheetFrame>
  );
}

// the board's lists 12 pt in from the sheet's edge, 10 pt over the search, 12 over the actions
const useStyles = makeStyles((colors) => ({
  body: { paddingHorizontal: 12, gap: 10 },
  pressed: { opacity: 0.7 },
  // the board's 8 pt status dot
  dot: { width: 8, height: 8, borderRadius: 4 },
  // `.search`: 40 pt, radius 10, on the surface with a line, the words in txt3
  // drawn 42 (the board's field), touched 44
  search: { height: 42, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 12, borderRadius: 10, borderWidth: 1, borderColor: colors.hairline, backgroundColor: colors.surface },
  searchText: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14.5 },
  actions: { flexDirection: "row", gap: 8, paddingTop: 2 },
  action: { flex: 1 },
}));
