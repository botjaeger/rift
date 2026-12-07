import { NewSheet } from "@/ui/NewSheet";

/** Where the old New tab sheet was (the pane's ⋯ menu, ⌘T): the New sheet on New tab. */
export default function NewTabSheet() {
  return <NewSheet initial="tab" />;
}
