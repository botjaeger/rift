import { Alert, Platform } from "react-native";

/** A destructive yes/no question; resolves true on the confirming button. */
export function confirmDestructive(title: string, message: string, action: string): Promise<boolean> {
  if (Platform.OS === "web") {
    // react-native-web's Alert has no buttons.
    return Promise.resolve(typeof window !== "undefined" && window.confirm(`${title}\n\n${message}`));
  }
  return new Promise((resolve) => {
    Alert.alert(
      title,
      message,
      [
        { text: "Cancel", style: "cancel", onPress: () => resolve(false) },
        { text: action, style: "destructive", onPress: () => resolve(true) },
      ],
      { cancelable: true, onDismiss: () => resolve(false) },
    );
  });
}

/** A destructive question with one or more ways to confirm (Close pane, Close tab); resolves the one picked, null on Cancel. */
export function confirmChoice<T>(title: string, message: string, actions: readonly { text: string; value: T }[]): Promise<T | null> {
  if (actions.length === 1) return confirmDestructive(title, message, actions[0]!.text).then((ok) => (ok ? actions[0]!.value : null));
  if (Platform.OS === "web") {
    // react-native-web's Alert has no buttons: the first way, confirmed
    const first = actions[0];
    return Promise.resolve(first && typeof window !== "undefined" && window.confirm(`${title}\n\n${message}`) ? first.value : null);
  }
  return new Promise((resolve) => {
    Alert.alert(
      title,
      message,
      [
        ...actions.map((a) => ({ text: a.text, style: "destructive" as const, onPress: () => resolve(a.value) })),
        { text: "Cancel", style: "cancel" as const, onPress: () => resolve(null) },
      ],
      { cancelable: true, onDismiss: () => resolve(null) },
    );
  });
}
