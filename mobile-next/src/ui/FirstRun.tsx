import { useRouter } from "expo-router";
import type { ReactNode } from "react";
import { ScrollView, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { statusBand, useOnSide } from "./Screen";
import { CONTROL_FONT_SCALE, font, ui, makeStyles, useColors } from "./theme";

/** The three steps; a bold run names what to look for on the computer. */
function useSteps(): ReactNode[] {
  const styles = useStyles();
  const b = (t: string) => <Text style={styles.bold}>{t}</Text>;
  return [
    "Open Rift on your Mac or Linux computer.",
    <>Go to {b("Settings › Remote access")} and turn it on.</>,
    <>Choose {b("Pair a phone")} and scan the code it shows.</>,
  ];
}

/**
 * First run (no computer paired): the laptop mark in the accent, "Connect
 * your computer" and what the app is, the three numbered steps, then Scan the code over Paste a
 * pairing link at the foot, each its own 46 pt.
 */
export function FirstRun() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const onSide = useOnSide();
  const steps = useSteps();
  return (
    <View style={styles.firstRun}>
      {/* scrolls on a short phone (320 × 568), where the steps would run under the buttons */}
      <ScrollView style={styles.flex} contentContainerStyle={[styles.firstBody, { paddingTop: statusBand(insets.top, onSide, 54) + 28 }]}>
        <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
          <Icon name="laptop" size={30} color={colors.accent} />
        </View>
        <Text style={styles.h1} accessibilityRole="header">
          Connect your computer
        </Text>
        <Text style={styles.lead}>Rift on your phone shows the tabs of Rift on your computer.</Text>
        <View accessibilityRole="list">
          {steps.map((text, i) => (
            <View key={i} style={styles.step} accessible>
              <Text style={styles.stepNo} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {i + 1}
              </Text>
              <Text style={styles.stepText}>{text}</Text>
            </View>
          ))}
        </View>
      </ScrollView>
      {/* the foot: flat, the buttons stacked */}
      <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
        <Button label="Scan the code" maxFontSizeMultiplier={CONTROL_FONT_SCALE} variant="primary" icon={<Icon name="scan" size={16} color={colors.onAccent} />} onPress={() => router.push("/scan")} />
        {/* the same neutral button as Add a computer's (one primary per screen) */}
        <Button label="Paste a pairing link" maxFontSizeMultiplier={CONTROL_FONT_SCALE} onPress={() => router.push("/add")} />
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  flex: { flex: 1, minWidth: 0 },
  firstRun: { flex: 1, backgroundColor: colors.bg },
  firstBody: { paddingHorizontal: 20, paddingBottom: 16, maxWidth: 560, width: "100%", alignSelf: "center" },
  h1: { ...font.title, color: colors.textBright, marginTop: 20, marginBottom: 8 },
  lead: { ...font.body, color: colors.textMuted, marginBottom: 20 },
  step: { flexDirection: "row", alignItems: "flex-start", gap: 12, paddingVertical: 12 },
  stepNo: { ...font.monoStrong, lineHeight: 22, minWidth: 12, color: colors.accent },
  stepText: { ...font.body, flex: 1, color: colors.text },
  bold: { fontFamily: ui(600), color: colors.textBright },
  actions: { paddingTop: 12, paddingHorizontal: 20, gap: 8 },
}));
