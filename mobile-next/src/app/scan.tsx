import { CameraView, useCameraPermissions, type BarcodeScanningResult } from "expo-camera";
import { useRouter } from "expo-router";
import { useRef, useState } from "react";
import { Linking, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { parsePairLink } from "@/pairing";
import { Button } from "@/ui/Button";
import { Icon } from "@/ui/Icon";
import { PageHeader } from "@/ui/Screen";
import { TEXT_FONT_SCALE, font, radius, makeStyles, PaletteProvider, paletteOf, useColors } from "@/ui/theme";
import { useAccess } from "@/ui/useAccess";
import { PHONE_DARK } from "@/themes.phone";
import { StatusBar } from "expo-status-bar";

/** The four accent corners of the viewfinder. */
function Corners() {
  const styles = useStyles();
  return (
    <>
      <View style={[styles.corner, styles.tl]} />
      <View style={[styles.corner, styles.tr]} />
      <View style={[styles.corner, styles.bl]} />
      <View style={[styles.corner, styles.br]} />
    </>
  );
}

/**
 * "Add a Computer" (before the camera is allowed, live, on a wrong code and while it is
 * blocked): a square viewfinder with four accent corners reads the code
 * Rift shows, the menu path under it. Before iOS asks for the camera the page says what it is for and
 * has one button, Continue (the HigCameraNew board: Apple's rule for a page before a permission); the
 * pairing link is on the page before (FirstRun, AddComputerRow), and at the foot here once the camera
 * is allowed or refused. The camera's black page keeps
 * the Dark theme's colours whatever the app's (palette.ts, CAMERA_TEXT).
 */
export default function ScanScreen() {
  return (
    <PaletteProvider palette={paletteOf(PHONE_DARK, useAccess())}>
      <StatusBar style="light" />
      <ScanPage />
    </PaletteProvider>
  );
}

function ScanPage() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const window = useWindowDimensions();
  // a 264 to 288 pt frame, smaller on a narrow or short phone (320 × 568) so the copy and
  // its buttons stay in sight; the page scrolls if they still do not fit
  const frame = Math.max(200, Math.min(288, window.width - 102, window.height - 360));
  const [permission, requestPermission] = useCameraPermissions();
  const [wrongCode, setWrongCode] = useState(false);
  // the camera could not start (none on this device, or another app holds it): said, not a dead frame
  const [noCamera, setNoCamera] = useState(false);
  const handled = useRef(false);

  const onScanned = ({ data }: BarcodeScanningResult) => {
    if (handled.current) return;
    if (!parsePairLink(data)) {
      setWrongCode(true);
      return;
    }
    handled.current = true;
    router.replace({ pathname: "/pair", params: { link: data.trim() } });
  };

  const granted = permission?.granted ?? false;
  const blocked = permission !== null && !permission.granted && !permission.canAskAgain;
  const close = () => (router.canGoBack() ? router.back() : router.replace("/"));

  const askOrBlocked = permission !== null && !granted;
  return (
    <View style={styles.fill}>
      <PageHeader title="Add a Computer" back={close} />
      {/* the viewfinder, the heading and its line centred
          under it, and at the foot Continue, or Open Settings over the paste link */}
      <ScrollView style={styles.flex} contentContainerStyle={styles.body}>
        <View style={[styles.viewfinder, { width: frame, height: frame }]} accessible={!granted || noCamera} accessibilityLabel="Camera view with a frame for the code">
          {granted ? (
            <CameraView
              style={StyleSheet.absoluteFill}
              facing="back"
              barcodeScannerSettings={{ barcodeTypes: ["qr"] }}
              onBarcodeScanned={onScanned}
              onMountError={() => setNoCamera(true)}
              accessibilityLabel="Camera viewfinder"
            />
          ) : null}
          {!granted || noCamera ? (
            <View style={styles.cameraMark}>
              <Icon name="scan" size={36} color={colors.textMuted} />
              <Text style={styles.markText} maxFontSizeMultiplier={TEXT_FONT_SCALE}>Scan QR code</Text>
            </View>
          ) : null}
          <Corners />
        </View>
        <View style={styles.copy}>
          {askOrBlocked && blocked ? (
            <Text style={styles.title} accessibilityRole="header">
              Camera Access Is Off
            </Text>
          ) : askOrBlocked ? (
            <Text style={styles.title} accessibilityRole="header">
              Scan the code on your computer
            </Text>
          ) : granted && noCamera ? (
            <Text style={styles.title} accessibilityRole="header">
              The camera is not available
            </Text>
          ) : null}
          <Text style={[styles.text, wrongCode && granted && styles.wrong]} accessibilityLiveRegion="polite">
            {askOrBlocked && blocked
              ? "Rift may not use the camera. Turn it on in Settings, or paste the pairing link instead."
              : askOrBlocked
                ? "Rift uses the camera only to read the pairing code."
              : granted && noCamera
                ? "This phone’s camera could not start. Paste the pairing link instead."
                : granted && wrongCode
                ? "That QR code is not a Rift pairing code."
                : "On your computer: Rift › Settings › Remote access › Pair a phone"}
          </Text>
        </View>
      </ScrollView>
      {/* stacked, each its own 46 pt; no hairline over them on the camera's ground */}
      <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
        {askOrBlocked ? (
          blocked ? (
            <Button label="Open Settings" maxFontSizeMultiplier={TEXT_FONT_SCALE} variant="primary" onPress={() => void Linking.openSettings()} />
          ) : (
            <Button label="Continue" maxFontSizeMultiplier={TEXT_FONT_SCALE} variant="primary" onPress={() => void requestPermission()} />
          )
        ) : null}
        {/* neutral, never a second accent button */}
        {askOrBlocked && !blocked ? null : <Button label="Paste a Pairing Link" maxFontSizeMultiplier={TEXT_FONT_SCALE} onPress={() => router.replace("/add")} />}
      </View>
    </View>
  );
}

const C = 24;
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.camera },
  flex: { flex: 1 },
  // the render: the viewfinder centred in the room over the foot
  body: { flexGrow: 1, alignItems: "center", justifyContent: "center", paddingHorizontal: 20, paddingVertical: 16 },
  viewfinder: { borderRadius: radius.control, overflow: "hidden", backgroundColor: colors.viewfinder },
  cameraMark: { ...StyleSheet.absoluteFill, alignItems: "center", justifyContent: "center", gap: 10 },
  markText: { ...font.labelSmall, color: colors.textMuted },
  // the render's corners: 24 pt, a 3 pt accent line, 16 in from the frame's edge, rounded 4
  corner: { position: "absolute", width: C, height: C, borderColor: colors.accent },
  tl: { left: 16, top: 16, borderLeftWidth: 3, borderTopWidth: 3, borderTopLeftRadius: 4 },
  tr: { right: 16, top: 16, borderRightWidth: 3, borderTopWidth: 3, borderTopRightRadius: 4 },
  bl: { left: 16, bottom: 16, borderLeftWidth: 3, borderBottomWidth: 3, borderBottomLeftRadius: 4 },
  br: { right: 16, bottom: 16, borderRightWidth: 3, borderBottomWidth: 3, borderBottomRightRadius: 4 },
  copy: { alignSelf: "stretch", paddingTop: 24, gap: 8 },
  title: { ...font.name, color: colors.textBright, textAlign: "center" },
  text: { ...font.bodySmall, color: colors.textMuted, textAlign: "center" },
  // a refusal, said in words at full strength (orange is for "needs you" only)
  wrong: { color: colors.textBright },
  actions: { paddingTop: 12, paddingHorizontal: 20, gap: 8 },
}));
