import { View } from "react-native";
import { isShell } from "@/programs";
import { programMark } from "@/paneView";
import { AgentLogo } from "./AgentLogo";
import { Icon } from "./Icon";
import { radius, makeStyles, useColors } from "./theme";

/**
 * A program's mark: a coding agent's own logo, the prompt for a shell, a window for anything else.
 * `agent`: the pane's title says it is an agent the app has no logo for (it keeps Claude Code's).
 * Decorative: the row around it is labelled.
 */
export function ProgramMark({ program, agent, size = 20, color }: { program: string | null; agent?: boolean; size?: number; color?: string }) {
  const colors = useColors();
  const logo = programMark(program).logo ?? (agent ? "claude" : null);
  // a colour given draws an agent's logo in it too (the Tabs sheet's muted marks)
  if (logo) return <AgentLogo logo={logo} size={size} tint={color ?? (logo === "opencode" ? colors.textBright : undefined)} />;
  return <Icon name={isShell(program) ? "shell" : "program"} size={size} color={color ?? colors.textBright} />;
}

/** The mark on a 36 pt tile of a control's fill (the tab switcher, the folder sheets). `scale`: with the text beside it (theme.ts `useIconScale`). */
export function ProgramTile({ program, agent, onFill, scale = 1 }: { program: string | null; agent?: boolean; onFill?: boolean; scale?: number }) {
  const styles = useStyles();
  return (
    <View style={[styles.tile, onFill && styles.onFill, scale > 1 && { width: 36 * scale, height: 36 * scale }]} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      <ProgramMark program={program} agent={agent} size={18 * scale} />
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  tile: { width: 36, height: 36, borderRadius: radius.control, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  onFill: { backgroundColor: colors.surface },
}));
