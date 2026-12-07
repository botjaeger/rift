import { AllTabs } from "@/ui/AllTabs";

/**
 * Where the old Panes page was (a hold on the dock's switcher): the All tabs sheet, whose split
 * tabs show their panes under them, one tap each (the UxTabs board: no Panes page).
 */
export default function PanesSheet() {
  return <AllTabs mode="sheet" />;
}
