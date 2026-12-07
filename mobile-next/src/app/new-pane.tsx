import { NewSheet } from "@/ui/NewSheet";

/** Where the old New pane sheet was (the pane's ⋯ menu, Split pane): the New sheet on Split this tab. */
export default function NewPaneSheet() {
  return <NewSheet initial="split" />;
}
