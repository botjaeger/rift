import { CameraView, useCameraPermissions, type BarcodeScanningResult } from "expo-camera";
import { useRouter } from "expo-router";
import { useRef, useState } from "react";
import { Linking, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { parsePairLink } from "@/pairing";
import { Button } from "@/ui/Button";
import { Icon } from "@/ui/Icon";
import { PageHeader } from "@/ui/Screen";
import { CONTROL_FONT_SCALE, ui, makeStyles, PaletteProvider, paletteOf, useColors } from "@/ui/theme";
import { DARK_DEFAULT } from "@/ui/palette";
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
 * "Pair a computer" (the ScanAsk, ScanLive, ScanWrong and ScanBlocked boards): the camera reads the code Rift shows. The camera's black
 * page keeps Dark Default's colours whatever the app's theme (palette.ts, CAMERA_TEXT).
 */
export default function ScanScreen() {
  return (
    <PaletteProvider palette={paletteOf(DARK_DEFAULT)}>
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
  // the board's 264 pt frame, smaller on a narrow or short phone (320 × 568) so the copy and
  // its buttons stay in sight; the page scrolls if they still do not fit
  const frame = Math.max(200, Math.min(264, window.width - 48, window.height - 420));
  const [permission, requestPermission] = useCameraPermissions();
  const [wrongCode, setWrongCode] = useState(false);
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
      <PageHeader title="Pair a computer" back={close} />
      {/* the Scan boards: the viewfinder 36 under the header, the heading and its line centred
          under it, and at the foot Allow camera (or Open Settings) over the paste link */}
      <ScrollView style={styles.flex} contentContainerStyle={styles.body}>
        <View style={[styles.viewfinder, { width: frame, height: frame }]} accessible={!granted} accessibilityLabel="Camera view with a frame for the code">
          {granted ? (
            <CameraView
              style={StyleSheet.absoluteFill}
              facing="back"
              barcodeScannerSettings={{ barcodeTypes: ["qr"] }}
              onBarcodeScanned={onScanned}
              accessibilityLabel="Camera viewfinder"
            />
          ) : (
            <View style={styles.cameraMark}>
              <Icon name="camera" size={40} color={colors.textDim} />
            </View>
          )}
          <Corners />
        </View>
        <View style={styles.copy}>
          <Text style={styles.title} accessibilityRole="header">
            {askOrBlocked && blocked ? "Camera access is off" : "Scan the code on your computer"}
          </Text>
          <Text style={[styles.text, wrongCode && granted && styles.wrong]} accessibilityLiveRegion="polite">
            {askOrBlocked && blocked
              ? "Rift may not use the camera. Turn it on in Settings, or paste the pairing link instead."
              : granted && wrongCode
                ? "That QR code is not a Rift pairing code."
                : "Rift › Settings › Remote access › Pair a phone"}
          </Text>
        </View>
      </ScrollView>
      {/* stacked, each its own 46 pt; no hairline over them on the camera's ground */}
      <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
        {askOrBlocked ? (
          blocked ? (
            <Button label="Open Settings" maxFontSizeMultiplier={CONTROL_FONT_SCALE} variant="primary" onPress={() => void Linking.openSettings()} />
          ) : (
            <Button label="Allow camera" maxFontSizeMultiplier={CONTROL_FONT_SCALE} variant="primary" onPress={() => void requestPermission()} />
          )
        ) : null}
        <Button label="Paste a pairing link" maxFontSizeMultiplier={CONTROL_FONT_SCALE} variant="text" icon={<Icon name="link" size={16} color={colors.accent} />} onPress={() => router.replace("/add")} />
      </View>
    </View>
  );
}

const C = 34;
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.camera },
  flex: { flex: 1 },
  body: { flexGrow: 1, alignItems: "center", paddingTop: 36, paddingHorizontal: 24, paddingBottom: 16 },
  viewfinder: { borderRadius: 16, overflow: "hidden" },
  cameraMark: { ...StyleSheet.absoluteFill, alignItems: "center", justifyContent: "center" },
  // `.corner`: 34 pt, a 3 pt accent line, rounded 14 on the frame's own corner
  corner: { position: "absolute", width: C, height: C, borderColor: colors.accent },
  tl: { left: 0, top: 0, borderLeftWidth: 3, borderTopWidth: 3, borderTopLeftRadius: 14 },
  tr: { right: 0, top: 0, borderRightWidth: 3, borderTopWidth: 3, borderTopRightRadius: 14 },
  bl: { left: 0, bottom: 0, borderLeftWidth: 3, borderBottomWidth: 3, borderBottomLeftRadius: 14 },
  br: { right: 0, bottom: 0, borderRightWidth: 3, borderBottomWidth: 3, borderBottomRightRadius: 14 },
  copy: { alignSelf: "stretch", paddingTop: 26, paddingHorizontal: 4, gap: 8 },
  title: { fontFamily: ui(600), color: colors.textBright, fontSize: 19, lineHeight: 25, textAlign: "center" },
  text: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14.5, lineHeight: 21, textAlign: "center" },
  // a refusal, said in words at full strength (orange is for "needs you" only)
  wrong: { color: colors.textBright },
  actions: { paddingTop: 10, paddingHorizontal: 16, gap: 8 },
}));
