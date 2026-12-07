import { AllTabs } from "@/ui/AllTabs";

/**
 * The All tabs sheet (the UxTabs board), over the pane: the dock's grid button and a tap on its
 * switcher open it here (`key`, `pane`: the pane under it, whose tab is raised).
 */
export default function AllTabsSheet() {
  return <AllTabs mode="sheet" />;
}
