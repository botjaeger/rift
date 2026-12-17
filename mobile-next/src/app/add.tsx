import { useRouter } from "expo-router";
import { useState } from "react";
import { KeyboardAvoidingView, ScrollView, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { parsePairLink } from "@/pairing";
import { Button } from "@/ui/Button";
import { Field } from "@/ui/Field";
import { ErrorText } from "@/ui/Notice";
import { PageHeader, SectionTitle } from "@/ui/Screen";
import { CONTROL_FONT_SCALE, font, ui, makeStyles } from "@/ui/theme";

/**
 * "Paste a pairing link" from Add a
 * computer: the link field, its error under it, Continue (the one primary) over "Scan the code
 * instead" (neutral) at the foot.
 */
export default function AddScreen() {
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);

  const next = () => {
    const link = text.trim();
    if (!parsePairLink(link)) {
      setError("Not a Rift pairing link. It starts with rift-remote://pair?");
      return;
    }
    setError(null);
    router.replace({ pathname: "/pair", params: { link } });
  };

  return (
    // padding on Android too: edge to edge (Android 15) the window no longer shrinks for the
    // keyboard, so Continue sat under it
    <KeyboardAvoidingView style={styles.fill} behavior="padding">
      <PageHeader title="Paste a pairing link" back={() => (router.canGoBack() ? router.back() : router.replace("/"))} />
      <ScrollView contentContainerStyle={styles.body} keyboardShouldPersistTaps="handled">
        <Text style={styles.text}>
          On your computer: <Text style={styles.bold}>Rift › Settings › Remote access › Pair a phone</Text>, then copy the link under the code. It works once,
          for 2 minutes.
        </Text>
        <SectionTitle style={styles.caption}>Pairing link</SectionTitle>
        <Field
          icon="paste"
          label="Pairing link"
          mono
          error={!!error}
          value={text}
          onChangeText={(t) => {
            setText(t);
            setError(null);
          }}
          onSubmitEditing={next}
          placeholder="rift-remote://pair?…"
          autoCapitalize="none"
          autoCorrect={false}
          spellCheck={false}
          keyboardType="url"
          returnKeyType="go"
          accessibilityHint="Paste the link that starts with rift-remote://pair"
        />
        {/* right under the field, 8 pt below it */}
        {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
      </ScrollView>
      {/* Continue over Scan the code instead */}
      <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
        {/* dimmed until there is something to check (AddEmpty) */}
        <Button label="Continue" maxFontSizeMultiplier={CONTROL_FONT_SCALE} variant="primary" disabled={text.trim() === ""} onPress={next} />
        <Button label="Scan the code instead" maxFontSizeMultiplier={CONTROL_FONT_SCALE} onPress={() => router.replace("/scan")} />
      </View>
    </KeyboardAvoidingView>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  body: { paddingTop: 20, paddingHorizontal: 20, paddingBottom: 16, maxWidth: 560, width: "100%", alignSelf: "center" },
  text: { ...font.bodySmall, color: colors.text },
  bold: { fontFamily: ui(500), color: colors.textBright },
  caption: { paddingTop: 22, paddingBottom: 8 },
  error: { paddingTop: 8 },
  // pinned to the foot, no rule over it
  actions: { paddingTop: 12, paddingHorizontal: 20, gap: 8 },
}));
