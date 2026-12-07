/**
 * Where a character key of the key row (`:` `q` `|` `~` …) goes. A program with its own keys
 * (vim, htop: the Full screen set) takes it at once, as it takes the row's Esc and ⌃C, while the
 * message box is empty: `:` then opens vim's command line, focused box or not. With words in the
 * box, or for a shell or an agent, it is typed into the box at the cursor (Send sends it).
 */
export function rowCharTarget({ keystrokes, running, draft }: { keystrokes: boolean; running: boolean; draft: string }): "program" | "box" {
  return keystrokes && running && draft === "" ? "program" : "box";
}
