import { useActionScope } from "@/ui/useActionScope";
import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { ScrollView, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { parsePairLink } from "@/pairing";
import { addressHost, relayHost } from "@/protocol/relay";
import { fleet, useApp } from "@/runtime";
import { Button } from "@/ui/Button";
import { Icon } from "@/ui/Icon";
import { ErrorText, Note, WarningText } from "@/ui/Notice";
import { CardBox, Group, ROW_HEIGHT } from "@/ui/Rows";
import { PageHeader } from "@/ui/Screen";
import { WaitCursor } from "@/ui/StatusMark";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles, useColors, useStacked } from "@/ui/theme";

type Phase = { t: "ready" } | { t: "pairing" } | { t: "failed"; message: string };

/** The computer's key as people compare it: its first 16 characters in fours ("R45t cRB3 9vYh rDdE"). */
function keyGroups(key: string): string {
  return (key.slice(0, 16).match(/.{1,4}/g) ?? []).join(" ");
}

/**
 * One label / value line of the details card (the board's `vrow`): the list's 52 pt row, the
 * label 15 bright, the value 14 muted; an address, the relay and the key in mono, the key bright.
 */
function Detail({ label, children, first, monoValue, bright }: { label: string; children: string; first?: boolean; monoValue?: boolean; bright?: boolean }) {
  const styles = useStyles();
  // at the accessibility text sizes the value goes under the label (as ValueRow): beside it both broke mid-word
  const stacked = useStacked();
  return (
    <View style={[styles.detail, stacked && styles.stacked, !first && styles.divider]} accessible accessibilityLabel={label ? `${label}: ${children}` : children}>
      {label || !stacked ? <Text style={styles.dt}>{label}</Text> : null}
      <Text style={[styles.dd, stacked && styles.under, monoValue && styles.mono, bright && styles.bright]}>{children}</Text>
    </View>
  );
}

/**
 * "Pair with <computer>?" (the Pair, PairViewOnly, PairAlready, Pairing and PairFailed boards), for a link from the scanner, a paste or a
 * deep link: nothing is sent until Pair.
 */
export default function PairScreen() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const params = useLocalSearchParams<{ link?: string }>();
  const scope = useActionScope(params.link);
  const s = useApp();
  const link = typeof params.link === "string" ? parsePairLink(params.link) : null;
  // The phase belongs to the link it was reached with: a new link opened while this screen
  // shows (a second scan or deep link) starts over at "ready" instead of the old error.
  const [state, setState] = useState<{ link?: string; phase: Phase }>({ phase: { t: "ready" } });
  const phase: Phase = state.link === params.link ? state.phase : { t: "ready" };
  const setPhase = (p: Phase) => setState({ link: params.link, phase: p });
  const cancelRef = useRef<(() => void) | null>(null);

  // Leaving the screen, or a new link arriving, stops a pairing attempt still in progress.
  useEffect(
    () => () => {
      cancelRef.current?.();
      cancelRef.current = null;
    },
    [params.link],
  );

  // A link this app already paired with (Android re-delivers the launching link when the activity
  // is recreated) goes to the root (All tabs), where the computer's tabs are, instead of asking again.
  const spent = link !== null && fleet.pairedWith(link);
  useEffect(() => {
    if (!spent || !link) return;
    router.dismissTo("/");
  }, [spent, link?.key, router]); // eslint-disable-line react-hooks/exhaustive-deps

  const cancel = () => {
    if (!scope.leave()) return;
    cancelRef.current?.();
    if (router.canGoBack()) router.back();
    else router.replace("/");
  };

  if (!link) {
    return (
      <View style={styles.fill}>
        <PageHeader title="Not a pairing code" back={cancel} />
        {/* the PairInvalid board: one line in the body's text, 16 under the header, 20 in */}
        <View style={styles.flex}>
          <Text style={styles.invalid}>This link is not a valid Rift pairing link. Create a new code on your computer and try again.</Text>
        </View>
        <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
          <Button
            label="Scan again" maxFontSizeMultiplier={CONTROL_FONT_SCALE}
            variant="primary"
            icon={<Icon name="scan" size={16} color={colors.onAccent} />}
            style={styles.flex}
            onPress={() => router.replace("/scan")}
          />
        </View>
      </View>
    );
  }

  const already = s.hosts.some((h) => h.record.key === link.key);

  const pair = async () => {
    const current = scope.capture();
    setPhase({ t: "pairing" });
    const attempt = fleet.pair(link);
    cancelRef.current = attempt.cancel;
    const r = await attempt.result;
    if (!current()) return;
    cancelRef.current = null;
    if (r.ok) {
      // the root (All tabs): the new computer's group, its tabs in the redesigned rows (a deep link can make
      // this the only screen, so dismiss to the root rather than go back)
      router.dismissTo("/");
    } else if (r.message !== "Cancelled.") {
      setPhase({ t: "failed", message: r.message });
    }
  };

  const addresses = link.addresses.map((a) => `${addressHost(a)} · LAN`);
  return (
    <View style={styles.fill}>
      <PageHeader title={`Pair with ${link.name}?`} back={cancel} />
      <ScrollView contentContainerStyle={styles.body}>
        <View style={styles.intro}>
          <View style={styles.tile} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
            <Icon name="laptop" size={20} color={colors.accent} />
          </View>
          <Text style={[styles.text, styles.flex]}>
            {link.permission === "operate"
              ? "This phone will see its tabs and panes and can run commands there."
              : "This phone will see its tabs and panes. It cannot run commands or send keys."}
          </Text>
        </View>
        <Group title="From the code" style={styles.group}>
          <CardBox>
            <Detail label="Computer" first>
              {link.name}
            </Detail>
            {addresses.map((a, i) => (
              <Detail key={a} label={i === 0 ? "Address" : ""} monoValue>
                {a}
              </Detail>
            ))}
            {link.relay ? (
              <Detail label="Relay" monoValue>
                {relayHost(link.relay)}
              </Detail>
            ) : null}
            <Detail label="Access">{link.permission === "operate" ? "Can run commands" : "View only"}</Detail>
            <Detail label="Key" monoValue bright>
              {keyGroups(link.key)}
            </Detail>
          </CardBox>
        </Group>
        <View style={styles.notes}>
          <Note>Check the key matches the one on your computer&apos;s screen.</Note>
          {link.relay ? <Note>Away from this network the phone connects through the relay, which forwards only encrypted traffic.</Note> : null}
          {already ? <WarningText>This computer is already paired. Pairing again replaces it.</WarningText> : null}
          {phase.t === "failed" ? <ErrorText>{phase.message}</ErrorText> : null}
          {phase.t === "pairing" ? (
            <View style={styles.progress} accessible accessibilityLiveRegion="polite" accessibilityLabel={`Connecting to ${link.name}`}>
              <WaitCursor size={14} />
              <Text style={styles.connecting}>Connecting to {link.name}…</Text>
            </View>
          ) : null}
        </View>
      </ScrollView>
      <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
        <Button label="Cancel" maxFontSizeMultiplier={CONTROL_FONT_SCALE} style={styles.cancel} onPress={cancel} />
        <Button
          label={phase.t === "failed" ? "Try again" : "Pair"} maxFontSizeMultiplier={CONTROL_FONT_SCALE}
          variant="primary"
          style={styles.pair}
          disabled={phase.t === "pairing" || !s.ready || s.loadError !== null}
          onPress={() => void pair()}
        />
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  flex: { flex: 1 },
  // the Pair boards: the intro 10 under the header and 20 in, the list 12 in (Settings' gutter)
  body: { paddingTop: 10, paddingHorizontal: 12, paddingBottom: 16, maxWidth: 560, width: "100%", alignSelf: "center" },
  // `.ico` at 40 pt: the raised ground, its line, the laptop in the accent
  tile: { width: 40, height: 40, borderRadius: 7, backgroundColor: colors.raised, borderWidth: 1, borderColor: colors.hairline, alignItems: "center", justifyContent: "center" },
  intro: { flexDirection: "row", alignItems: "flex-start", gap: 14, paddingHorizontal: 8, paddingBottom: 4 },
  group: { paddingTop: 18 },
  text: { fontFamily: ui(400), color: colors.text, fontSize: 15, lineHeight: 22 },
  invalid: { fontFamily: ui(400), color: colors.text, fontSize: 15, lineHeight: 22, paddingVertical: 16, paddingHorizontal: 20 },
  // the notes 8 apart, 20 in from the page's edge
  notes: { paddingTop: 8, paddingHorizontal: 8, gap: 16 },
  detail: { flexDirection: "row", alignItems: "center", minHeight: ROW_HEIGHT.regular, paddingHorizontal: 14, paddingVertical: 8, gap: 12 },
  // the list's soft hairline, inside the 52 pt (`.row` is border-box)
  divider: { borderTopWidth: 1, borderTopColor: colors.soft },
  dt: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  dd: { fontFamily: ui(400), flex: 1, color: colors.textMuted, fontSize: 14, lineHeight: 19, textAlign: "right" },
  stacked: { flexDirection: "column", alignItems: "flex-start", gap: 2 },
  under: { flex: 0, textAlign: "left" },
  mono: { fontFamily: mono },
  bright: { color: colors.textBright },
  progress: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 8 },
  connecting: { fontFamily: ui(400), color: colors.text, fontSize: 14, lineHeight: 20 },
  // the board's foot: a hairline, 10 pt to the buttons, equal halves 8 apart
  actions: { flexDirection: "row", gap: 8, paddingTop: 10, paddingHorizontal: 16, borderTopWidth: 1, borderTopColor: colors.soft },
  cancel: { flex: 1 },
  pair: { flex: 1 },
}));
