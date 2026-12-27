import { useLocalSearchParams } from "expo-router";
import type { ChipOpen } from "@/promptChips";
import { ChipSheet } from "@/ui/ChipSheet";

const MENUS: readonly ChipOpen[] = ["dirs", "branches", "changes", "pr", "python", "php", "docker", "elapsed"];

/** A prompt chip's sheet over the pane (ui/ChipSheet.tsx; This Pane shows it as a page of its own sheet). params: `key`, `pane`, `menu`. */
export default function ChipsScreen() {
  const { key, pane, menu } = useLocalSearchParams<{ key: string; pane: string; menu: string }>();
  return <ChipSheet hostKey={key} paneId={Number(pane)} menu={MENUS.find((m) => m === menu) ?? "dirs"} />;
}
