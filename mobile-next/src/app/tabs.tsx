import { AllTabs } from "@/ui/AllTabs";

/**
 * The Tabs sheet (the Stitch Tab list render), over the pane: a tap on the pane's tab pill opens
 * it here (`key`, `pane`: the pane under it, whose tab is tinted with a ✓).
 */
export default function AllTabsSheet() {
  return <AllTabs mode="sheet" />;
}
