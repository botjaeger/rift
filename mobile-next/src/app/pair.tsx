import { useActionScope } from "@/ui/useActionScope";
import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { ScrollView, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { parsePairLink } from "@/pairing";
import { addressHost, relayHost } from "@/protocol/relay";
import { fleet, useApp } from "@/runtime";
import { Button } from "@/ui/Button";
import { keyGroups } from "@/computers";
import { spokenLabel } from "@/ui/format";
import { ErrorText, Note, WarningText } from "@/ui/Notice";
import { needsNewCode } from "@/ui/pairFailure";
import { PageHeader } from "@/ui/Screen";
import { WaitCursor } from "@/ui/StatusMark";
import { CONTROL_FONT_SCALE, font, monoSemibold, radius, makeStyles } from "@/ui/theme";

type Phase = { t: "ready" } | { t: "pairing" } | { t: "failed"; message: string; rescan: boolean };

/**
 * "Pair", for a link from the scanner, a paste
 * or a deep link: the computer, then its key to compare with the one on the computer's screen;
 * Pair (the one primary) over Cancel at the foot. Nothing is sent until Pair.
 */
export default function PairScreen() {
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
        {/* one line in the body's text */}
        <View style={styles.flex}>
          <Text style={styles.invalid}>This link is not a valid Rift pairing link. Create a new code on your computer and try again.</Text>
        </View>
        <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
          <Button label="Scan again" maxFontSizeMultiplier={CONTROL_FONT_SCALE} variant="primary" onPress={() => router.replace("/scan")} />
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
      // Home, with the new computer's tabs (a deep link can make this the only screen, so dismiss
      // to the root rather than go back)
      void fleet.setLastView({ host: link.key, pane: null });
      router.dismissTo("/");
    } else if (r.message !== "Cancelled.") {
      setPhase({ t: "failed", message: r.message, rescan: needsNewCode(r.failure) });
    }
  };

  const where = [...link.addresses.map((a) => `${addressHost(a)} · LAN`), ...(link.relay ? [`${relayHost(link.relay)} · relay`] : [])];
  return (
    <View style={styles.fill}>
      <PageHeader title="Pair" back={cancel} />
      <ScrollView contentContainerStyle={styles.body}>
        <View style={styles.card} accessible accessibilityLabel={spokenLabel("Computer", link.name, ...where)}>
          <Text style={styles.cardLabel}>Computer</Text>
          <Text style={styles.name}>{link.name}</Text>
          {where.map((w) => (
            <Text key={w} style={styles.meta} numberOfLines={1}>
              {w}
            </Text>
          ))}
        </View>
        <View style={styles.card} accessible accessibilityLabel={spokenLabel("Compare this key with the one on your computer’s screen", keyGroups(link.key))}>
          <Text style={styles.cardLabel}>Compare this key with the one on your computer’s screen</Text>
          <Text style={styles.key} selectable>
            {keyGroups(link.key)}
          </Text>
        </View>
        <View style={styles.notes}>
          <Note>
            {link.permission === "operate"
              ? "This phone will see its tabs and panes and can run commands there."
              : "This phone will see its tabs and panes. It cannot run commands or send keys."}
          </Note>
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
      {/* the action full width, Cancel under it, pinned at the foot */}
      <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
        <Button
          label={phase.t === "failed" ? (phase.rescan ? "Scan again" : "Try again") : "Pair"}
          maxFontSizeMultiplier={CONTROL_FONT_SCALE}
          variant="primary"
          disabled={phase.t === "pairing" || !s.ready || s.loadError !== null}
          onPress={() => (phase.t === "failed" && phase.rescan ? router.replace("/scan") : void pair())}
        />
        <Button label="Cancel" maxFontSizeMultiplier={CONTROL_FONT_SCALE} onPress={cancel} />
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  flex: { flex: 1 },
  // the cards centred in the room over the foot, 8 apart
  body: { flexGrow: 1, justifyContent: "center", paddingHorizontal: 20, paddingVertical: 16, gap: 8, maxWidth: 560, width: "100%", alignSelf: "center" },
  card: { backgroundColor: colors.sheet, borderRadius: radius.control, padding: 12, gap: 4 },
  cardLabel: { ...font.labelSmall, color: colors.textMuted },
  name: { ...font.name, color: colors.textBright },
  meta: { ...font.mono, color: colors.textMuted },
  // read off and compared with the computer's screen, so larger than any other mono
  key: { fontFamily: monoSemibold, color: colors.textBright, fontSize: 20, lineHeight: 28, letterSpacing: 0.5 },
  invalid: { ...font.body, color: colors.text, paddingVertical: 16, paddingHorizontal: 20 },
  notes: { paddingTop: 12, gap: 12 },
  progress: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 8 },
  connecting: { ...font.bodySmall, color: colors.text },
  // stacked, 8 apart, no rule over them
  actions: { gap: 8, paddingTop: 12, paddingHorizontal: 20, maxWidth: 560, width: "100%", alignSelf: "center" },
}));
