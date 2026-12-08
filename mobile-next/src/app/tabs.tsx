import { AllTabs } from "@/ui/AllTabs";

/**
 * The All tabs sheet (the UxTabs board), over the pane: a tap on the pane's tab switcher opens it
 * here (`key`, `pane`: the pane under it, whose tab is raised).
 */
export default function AllTabsSheet() {
  return <AllTabs mode="sheet" />;
}
