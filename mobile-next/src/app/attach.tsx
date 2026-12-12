import { useActionScope } from "@/ui/useActionScope";
import * as Clipboard from "expo-clipboard";
import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo, View } from "react-native";
import { clipboardFiles } from "../../modules/rift-keys";
import { draftKey, hasFeature } from "@/fleet";
import { attachedItem, pending, PENDING_FULL, readClipboard, routeRefusal, type AttachRules, type Attached } from "@/pending";
import { AT_PROMPT } from "@/upload";
import { spokenLabel } from "@/ui/format";
import { pickFile } from "@/pickFile";
import { pickLibraryPhoto, takePhoto } from "@/pickPhoto";
import { useApp, useLock } from "@/runtime";
import { SheetFrame } from "@/ui/SheetFrame";
import { ErrorText, Note, WarningText } from "@/ui/Notice";
import type { IconName } from "@/ui/Icon";
import { NavRow, RowCard, RowGlyph, RowStack } from "@/ui/Rows";
import { makeStyles } from "@/ui/theme";

const PASTE_LINE = "Text, an image or a file from the clipboard";

/**
 * The Attach sheet (the Attach board), opened by the message box's +: Paste from clipboard,
 * Photo library, Take a photo, File. Text goes into the box, an image or file becomes a token in it
 * until Send (pending.ts); the sheet then closes back to the pane, which keeps its draft. Cancel
 * (Close, or the sheet's swipe) changes nothing. At a shell prompt an image or file is refused,
 * as a Paste is: there is no program to take it.
 */
export default function AttachSheet() {
  const { key, pane: paneParam, program, running } = useLocalSearchParams<{ key: string; pane: string; program?: string; running?: string }>();
  const paneId = Number(paneParam);
  const router = useRouter();
  const s = useApp();
  const lock = useLock();
  const scope = useActionScope(`${key}:${paneId}`);
  const host = s.hosts.find((h) => h.record.key === key);
  const [error, setError] = useState<string | null>(null);
  // one at a time: a picker or a clipboard read is out
  const out = useRef(false);
  const [busy, setBusy] = useState(false);
  const box = draftKey(key, paneId);
  const inProgram = running === "1";
  const rules: AttachRules = { atPrompt: !inProgram, image: hasFeature(host, "upload"), file: hasFeature(host, "upload_files") };

  const close = () => {
    if (scope.leave()) router.back();
  };
  // Presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (lock.locked) close();
  });

  // What a route gave: text for the box, an item to wait in it, or why not (the sheet stays).
  const deliver = (a: Attached) => {
    if (a.kind === "none") return;
    if (a.kind === "error") return setError(a.message);
    if (a.kind === "text") {
      if (inProgram && !hasFeature(host, "text")) return setError("Rift on this computer is too old to type into programs. Update it.");
      pending.giveText(box, a.text);
    } else if (!pending.add(box, a.item)) return setError(PENDING_FULL);
    // an item's token announces itself when the box places it
    if (a.kind === "text") AccessibilityInfo.announceForAccessibility("Pasted");
    close();
  };

  // runs `route` once at a time; a refusal that needs no picker comes first (`file`: the route's kind)
  const route = async (file: boolean, get: () => Promise<Attached>) => {
    if (out.current) return;
    setError(null);
    const why = routeRefusal(file, rules);
    if (why) return setError(why);
    out.current = true;
    setBusy(true);
    const current = scope.capture();
    try {
      const a = await get();
      if (current()) deliver(a);
    } finally {
      out.current = false;
      setBusy(false);
    }
  };
  const photo = (pick: typeof pickLibraryPhoto) => async (): Promise<Attached> => {
    const r = await pick();
    if (r === null) return { kind: "none" };
    return r.ok ? attachedItem({ ok: true, b64: r.b64 }, rules) : { kind: "error", message: r.message };
  };
  const paste = async () => {
    if (out.current) return;
    setError(null);
    out.current = true;
    setBusy(true);
    const current = scope.capture();
    try {
      const a = await readClipboard(Clipboard, clipboardFiles, rules);
      if (current()) deliver(a);
    } finally {
      out.current = false;
      setBusy(false);
    }
  };

  const styles = useStyles();
  const name = host?.record.name ?? "";
  // said before a tap (the AttachAtPrompt and AttachOldRift boards): no program to take an image or
  // file, or a Rift too old to take either; at a prompt only Paste stays (its text goes in the command line)
  const before = !inProgram ? AT_PROMPT : !rules.image && !rules.file ? "Rift on this computer cannot take files from the phone. Update it." : null;
  return (
    // "To claude on MacBook Pro": the program it goes to, else this pane
    <SheetFrame board="attach" fit title="Attach" subtitle={`To ${inProgram && program ? program : "this pane"} on ${name || "a computer not found"}`} onClose={close} bodyStyle={styles.body}>
      {/* said before anything went wrong: a muted note at a prompt, a caution for an old Rift; red
          (and announced at once) only for what failed (R5: red is for errors and destructive words) */}
      {before && !error ? (
        inProgram ? <WarningText style={styles.line}>{before}</WarningText> : <Note style={styles.line}>{before}</Note>
      ) : null}
      {error ? <ErrorText style={styles.line}>{error}</ErrorText> : null}
      <RowStack>
        {/* The same clipboard read as the key row's Paste. iOS's own paste control (no "Allow Paste"
            prompt) got no paste on a phone inside this sheet, which iOS draws scaled. */}
        {/* at a prompt the AttachAtPrompt board draws it at .45: an image or file has no program to
            take it; it stays tappable, its text still goes in the command line */}
        <View style={!inProgram && styles.atPrompt}>
          <Row icon="paste" title="Paste" line={PASTE_LINE} disabled={busy} onPress={() => void paste()} />
        </View>
        {inProgram ? (
          <>
            <Row
              rule
              icon="photo"
              title="Photo library"
              line="Choose a photo to send"
              disabled={busy}
              onPress={() => void route(false, photo(pickLibraryPhoto))}
            />
            <Row rule icon="camera" title="Take a photo" line="Opens the camera" disabled={busy} onPress={() => void route(false, photo(takePhoto))} />
            <Row
              rule
              icon="file"
              title="File"
              line="Choose a file to send"
              disabled={busy}
              onPress={() =>
                void route(true, async () => {
                  const r = await pickFile();
                  return attachedItem(r.file, rules, r.name);
                })
              }
            />
          </>
        ) : null}
      </RowStack>
    </SheetFrame>
  );
}

/** One way in (the Stitch "Top bar · Attach" render): its own flat card (R13), the route's icon, its line under it, no ›. */
function Row({ icon, title, line, disabled, onPress }: { icon: IconName; title: string; line: string; rule?: boolean; disabled: boolean; onPress: () => void }) {
  return (
    <RowCard>
      <NavRow
        first
        label={title}
        detail={line}
        accessibilityLabel={spokenLabel(title, line)}
        disabled={disabled}
        chevron={false}
        leading={<RowGlyph name={icon} />}
        onPress={onPress}
      />
    </RowCard>
  );
}

// R13: the rows 16 pt from the sheet's edges, 8 apart; a note over them 4 further in, 10 above
const useStyles = makeStyles(() => ({
  body: { paddingHorizontal: 16, gap: 10 },
  line: { paddingHorizontal: 4 },
  atPrompt: { opacity: 0.45 },
}));
