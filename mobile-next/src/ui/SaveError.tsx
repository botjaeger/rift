import { StyleSheet } from "react-native";
import { useApp } from "@/runtime";
import { ErrorText } from "./Notice";

/**
 * A settings change this phone could not save (it was put back), until a change saves: the
 * SettingsSaveError board's red note under the header, 8 pt down and 20 pt in.
 */
export function SaveError() {
  const error = useApp().settingsError;
  return error ? <ErrorText style={styles.error}>{error}</ErrorText> : null;
}

const styles = StyleSheet.create({
  error: { paddingTop: 8, paddingHorizontal: 20 },
});
