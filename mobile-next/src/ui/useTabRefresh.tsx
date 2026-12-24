import { useState } from "react";
import { AccessibilityInfo, RefreshControl, type AccessibilityActionEvent } from "react-native";
import { fleet } from "@/runtime";
import type { TitleActions } from "@/ui/Screen";
import { useColors } from "@/ui/theme";

/**
 * Pull to refresh for a list of tabs: `control` is the list's `refreshControl`, `actions` the same
 * action on the page's title for a screen reader. `keys`: the computers the list shows. `enabled`
 * false: no pull (Android; on iOS a list that does not scroll has none).
 */
export function useTabRefresh(keys: readonly string[], enabled = true) {
  const colors = useColors();
  const [refreshing, setRefreshing] = useState(false);
  const refresh = () => {
    setRefreshing(true);
    void fleet.refreshTabs(keys).finally(() => setRefreshing(false));
  };
  const actions: TitleActions = {
    accessibilityActions: [{ name: "refresh", label: "Refresh tabs" }],
    onAccessibilityAction: (e: AccessibilityActionEvent) => {
      if (e.nativeEvent.actionName !== "refresh") return;
      AccessibilityInfo.announceForAccessibility("Refreshing tabs");
      refresh();
    },
  };
  const control = (
    <RefreshControl refreshing={refreshing} onRefresh={refresh} enabled={enabled} tintColor={colors.accent} colors={[colors.accent]} progressBackgroundColor={colors.sheet} />
  );
  return { control, actions };
}
