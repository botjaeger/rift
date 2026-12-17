// What a pane's program is, for its mark (ui/ProgramMark.tsx). Pure.

const SHELLS: ReadonlySet<string> = new Set(["shell", "sh", "zsh", "bash", "fish", "nu", "ksh", "tcsh", "csh", "dash", "pwsh", "powershell", "cmd"]);

/** Whether `program` (a name, a path, or a command line) is a shell; no program at all is one at its prompt. */
export function isShell(program: string | null): boolean {
  const word = program?.trim().split(/\s+/)[0] ?? "";
  const name = (word.split("/").at(-1) ?? "").replace(/^-/, "").replace(/\.exe$/i, "").toLowerCase();
  return name === "" || SHELLS.has(name);
}
