import { useRef } from "react";
import { Platform, Text } from "react-native";
import { phoneClipboard } from "@/phoneClipboard";
import { clipboardFiles } from "../../modules/rift-keys";
import { attachedItem, readClipboard, routeRefusal, type AttachRules, type Attached } from "@/pending";
import { pickFile } from "@/pickFile";
import { pickLibraryPhoto, takePhoto } from "@/pickPhoto";
import { TileMenu, type MenuPlace } from "./TileMenu";
import { CONTROL_FONT_SCALE, font, makeStyles } from "./theme";

/** The ways something gets into the message box. */
export type AttachRoute = "photo" | "camera" | "file" | "paste";

/** What the menu says before a tap: a prompt has no program to take an image or a file, an old Rift takes neither. */
export const attachNote = (rules: AttachRules): string | null =>
  rules.atPrompt ? "Photos and files need a running program." : !rules.image && !rules.file ? "Rift on this computer cannot take files from the phone. Update it." : null;

/** Runs a route: what it gave, or why not. A refusal that needs no picker comes first. */
export async function attachFrom(route: AttachRoute, rules: AttachRules): Promise<Attached> {
  if (route === "paste") return readClipboard(phoneClipboard, clipboardFiles, rules);
  const why = routeRefusal(route === "file", rules);
  if (why) return { kind: "error", message: why };
  if (route === "file") {
    const r = await pickFile();
    return attachedItem(r.file, rules, r.name);
  }
  const r = await (route === "photo" ? pickLibraryPhoto : takePhoto)();
  if (r === null) return { kind: "none" };
  return r.ok ? attachedItem({ ok: true, b64: r.b64 }, rules) : { kind: "error", message: r.message };
}

/**
 * The message box's + menu, over its button: Photo, Camera, File, Paste. At a shell prompt an image
 * or file has no program to take it: only Paste stays (its text goes in the command line). `onRoute`
 * comes once the menu is gone, so a picker opens over the pane.
 */
export function AttachMenu({
  at,
  open,
  rules,
  onRoute,
  onDismiss,
}: {
  at: MenuPlace;
  open: boolean;
  rules: AttachRules;
  onRoute: (route: AttachRoute) => void;
  onDismiss: () => void;
}) {
  const styles = useStyles();
  const chosen = useRef<AttachRoute | null>(null);
  const gone = () => {
    const route = chosen.current;
    chosen.current = null;
    if (route) onRoute(route);
  };
  // only iOS tells when a menu has gone; elsewhere a picker opens over one that is going
  const pick = (route: AttachRoute) => {
    chosen.current = route;
    if (Platform.OS !== "ios") gone();
  };
  const note = attachNote(rules);
  const held = note !== null;
  return (
    <TileMenu
      label="Attach"
      at={at}
      visible={open}
      onGone={gone}
      onDismiss={onDismiss}
      tiles={[
        { icon: "photo", label: "Photo", hint: "Choose a photo to send", onPress: held ? undefined : () => pick("photo") },
        { icon: "camera", label: "Camera", hint: "Takes a photo to send", onPress: held ? undefined : () => pick("camera") },
        { icon: "file", label: "File", hint: "Choose a file to send", onPress: held ? undefined : () => pick("file") },
        { icon: "paste", label: "Paste", hint: "Text, an image or a file from the clipboard", onPress: () => pick("paste") },
      ]}
    >
      {note ? (
        <Text style={styles.note} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {note}
        </Text>
      ) : null}
    </TileMenu>
  );
}

const useStyles = makeStyles((colors) => ({
  note: { ...font.bodySmall, color: colors.textMuted, paddingHorizontal: 6, paddingBottom: 4 },
}));
