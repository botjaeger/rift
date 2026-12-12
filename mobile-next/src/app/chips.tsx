import { useActionScope } from "@/ui/useActionScope";
import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useState, type ReactNode } from "react";
import { AccessibilityInfo, Linking, Pressable, Text, View } from "react-native";
import { branchRows, childPath, chipBlocked, chipCommand, dirRows, parentPath, hostHome, tildePath, type ChipAction } from "@/chips";
import { canOperate, hasFeature } from "@/fleet";
import { runningProgram } from "@/now";
import { runsAgent } from "@/paneView";
import { containerRows, dockerTitle, elapsedBody, isPrUrl, versionRows, type ChipOpen } from "@/promptChips";
import type { BranchesMsg, ChangedFile, ChangesMsg, ChipMsg, DirsMsg } from "@/protocol/types";
import { fleet, useApp, useLock } from "@/runtime";
import { findPane, paneTitle, tabTitle } from "@/topology";
import { Button } from "@/ui/Button";
import { Icon } from "@/ui/Icon";
import { Field } from "@/ui/Field";
import { ErrorText, WarningText } from "@/ui/Notice";
import type { ColorName } from "@/ui/palette";
import { SheetFrame } from "@/ui/SheetFrame";
import { CHEVRON, RowCard, RowGlyph, RowStack } from "@/ui/Rows";
import { WaitCursor } from "@/ui/StatusMark";
import { CONTROL_FONT_SCALE, mono, monoBold, ui, makeStyles, useColors } from "@/ui/theme";

type Menu = ChipOpen;
type Answer = DirsMsg | BranchesMsg | ChangesMsg | ChipMsg;
const MENUS: readonly Menu[] = ["dirs", "branches", "changes", "pr", "python", "php", "docker", "elapsed"];

// a changed file's status letter in its colour on its tint (Stitch top-bar-changes: M amber, A green,
// D red, ? muted)
const STATUS: Record<string, { word: string; color: ColorName; tint: "warningBadge" | "successBadge" | "errorBadge" | "accentBadge" | "selected" }> = {
  M: { word: "modified", color: "warning", tint: "warningBadge" },
  A: { word: "added", color: "success", tint: "successBadge" },
  D: { word: "deleted", color: "error", tint: "errorBadge" },
  R: { word: "renamed", color: "accent", tint: "accentBadge" },
  C: { word: "copied", color: "accent", tint: "accentBadge" },
  T: { word: "type changed", color: "warning", tint: "warningBadge" },
  "?": { word: "untracked", color: "textMuted", tint: "selected" },
  U: { word: "conflicted", color: "error", tint: "errorBadge" },
};

/**
 * One row of a chip sheet, its own card (RowCard, R13): 52 pt, 8 over and under, 14 in, 12
 * between; what leads it (an icon, a status letter), the label (JetBrains Mono for a folder, a
 * branch, a file, a service; Geist for words), a line under it, a value at its end, then a ›.
 */
function MenuRow({
  leading,
  label,
  labelMono = true,
  labelColor,
  sub,
  subMono,
  right,
  chevron,
  faded,
  current,
  selected,
  labelHead,
  disabled,
  spoken,
  onPress,
}: {
  leading?: ReactNode;
  /** Words, or Text runs (Create's typed name in mono, the accent). */
  label: ReactNode;
  labelMono?: boolean;
  labelColor?: string;
  /** The line under the label (a file's folder, a container's ports and uptime). */
  sub?: string;
  /** The line under is a folder (Changes). */
  subMono?: boolean;
  right?: ReactNode;
  chevron?: boolean;
  /** The current branch: shown, not a choice (the board's .6). */
  faded?: boolean;
  /** The current version: not a choice, but drawn at full strength (the Python board). */
  current?: boolean;
  /** The current branch (Stitch top-bar-switch-branch): on the accent's tint, its name in the accent. */
  selected?: boolean;
  /** A path: cut at its start, so the file's name shows. */
  labelHead?: boolean;
  disabled?: boolean;
  spoken: string;
  onPress: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <RowCard selected={selected}>
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spoken}
      accessibilityState={{ disabled: !!disabled, selected: !!selected }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [styles.row, pressed && styles.pressed, faded ? styles.faded : disabled && !current && !selected && styles.disabled]}
    >
      {leading}
      <View style={styles.text}>
        <Text
          style={[styles.label, labelMono && styles.mono, selected && { color: colors.accent }, labelColor ? { color: labelColor } : null]}
          numberOfLines={1}
          ellipsizeMode={labelHead ? "head" : "tail"}
        >
          {label}
        </Text>
        {sub ? (
          <Text style={[styles.sub, subMono && styles.mono]} numberOfLines={1}>
            {sub}
          </Text>
        ) : null}
      </View>
      {right}
      {chevron ? (
        <View style={styles.chevron} importantForAccessibility="no">
          <Icon name="forward" size={CHEVRON} color={colors.textMuted} />
        </View>
      ) : null}
    </Pressable>
    </RowCard>
  );
}

/** A row's value at its end (R9: muted, JetBrains Mono for a path or a number; Geist for words). */
function RowValue({ children, color, mono: monoValue }: { children: string; color?: string; mono?: boolean }) {
  const styles = useStyles();
  return (
    <Text style={[styles.value, monoValue && styles.monoValue, color ? { color } : null]} numberOfLines={1} ellipsizeMode={monoValue ? "head" : "tail"}>
      {children}
    </Text>
  );
}

/** Nothing to list (the boards' `empty`): one line, Geist 600 16, centred, 30 pt over and under. */
function Empty({ children }: { children: string }) {
  const styles = useStyles();
  return (
    <View style={styles.empty} accessible accessibilityRole="text">
      <Text style={styles.emptyText}>{children}</Text>
    </View>
  );
}

/**
 * A prompt chip's sheet (Stitch top-bar-change-folder, -switch-branch, -changes; the PullRequest,
 * Python*, Php, Docker* and TimeOnTab boards): what the desktop's chip opens. Change folder browses
 * in the sheet and "cd here" (pinned, R4) runs the `cd`; a branch runs `git checkout` (the Confirm
 * sheet first with Ask before running on); a changed file opens its diff. While Claude or another
 * program runs in the pane, browsing still works but nothing is typed into it ("Quit Claude to cd").
 */
export default function ChipsScreen() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const { key, pane: paneParam, menu: menuParam } = useLocalSearchParams<{ key: string; pane: string; menu: string }>();
  const menu: Menu = MENUS.find((m) => m === menuParam) ?? "dirs";
  const paneId = Number(paneParam);
  const scope = useActionScope(`${key}:${paneId}:${menu}`);
  const s = useApp();
  const lock = useLock();
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [sending, setSending] = useState(false);
  // Change folder: the pane's own folder (its first answer), and a folder being opened
  const [home, setHome] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);

  // Presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (lock.locked && scope.leave()) router.back();
  }, [lock.locked, router, scope]);

  useEffect(() => {
    let live = true;
    const asked =
      menu === "dirs" || menu === "branches" || menu === "changes" ? fleet.chipMenu(key, paneId, menu) : fleet.chipDetail(key, paneId, menu);
    void asked.then((r) => {
      if (!live) return;
      if (r.ok) {
        setAnswer(r.msg);
        if (r.msg.t === "dirs") setHome(r.msg.cwd);
      } else setError(r.message);
    });
    return () => {
      live = false;
    };
  }, [key, paneId, menu]);

  const host = s.hosts.find((h) => h.record.key === key);
  // the computer's own home, as its folder chip says it: paths read as the desktop shortens them
  const userHome = hostHome(host?.windows);
  const loc = host ? findPane(host.windows, paneId) : null;
  // the boards' "runs rift-use in api": the tab; its pane too only where the tab is split
  const where = loc ? (loc.tab.panes.length > 1 ? paneTitle(loc) : tabTitle(loc.tab)) : "this pane";
  const operate = host ? canOperate(host) : false;
  // Claude or another program in the pane: a cd or checkout would be typed into it, not the shell
  const program = loc ? runningProgram(loc.pane) : null;
  const agent = !!loc && runsAgent(loc.pane);
  const blocked = (kind: ChipAction["kind"]) => chipBlocked(program, agent, kind);
  // Change folder browses (feature `dirs_path`): Parent folder and a folder open in the sheet,
  // one button runs the cd; without it every pick runs its cd at once
  const dirs = answer?.t === "dirs" ? answer : null;
  const browses = menu === "dirs" && operate && hasFeature(host, "dirs_path") && !!dirs?.cwd?.startsWith("/");
  const openFolder = async (path: string) => {
    const current = scope.capture();
    setOpening(true);
    setError(null);
    const r = await fleet.chipMenu(key, paneId, "dirs", path);
    if (!current()) return;
    setOpening(false);
    if (r.ok) {
      setAnswer(r.msg);
      setQuery("");
      AccessibilityInfo.announceForAccessibility(`Showing ${r.msg.cwd ? tildePath(r.msg.cwd, userHome) : "the folder"}`);
    } else setError(r.message);
  };

  const act = async (action: ChipAction) => {
    const current = scope.capture();
    const held = blocked(action.kind);
    if (held) {
      setError(held);
      return;
    }
    if (s.settings.askBeforeRun) {
      // the same path as Run: the Confirm sheet, which builds the command from the action
      router.push({
        pathname: "/confirm",
        params: {
          key,
          pane: String(paneId),
          parent: "1",
          chip: action.kind,
          arg: action.kind === "cd" ? action.name : action.kind === "run" ? action.command : action.branch,
        },
      });
      return;
    }
    setSending(true);
    setError(null);
    // a cd or checkout finishes at once (a version switch too, logs follow forever): no "Notify me" for it
    const r = await fleet.run(key, paneId, chipCommand(action), { fromDraft: false, notify: false });
    setSending(false);
    if (!current()) return;
    if (r.ok) {
      AccessibilityInfo.announceForAccessibility(`Ran ${chipCommand(action)}`);
      if (scope.leave()) router.back();
    } else setError(r.message);
  };

  const detail = answer?.t === "chip" ? answer : null;
  const title =
    menu === "dirs"
      ? "Change folder"
      : menu === "branches"
        ? "Switch branch"
        : menu === "changes"
          ? "Changes"
          : detail?.kind === "pr"
            ? `PR #${detail.number} · ${detail.state}`
            : detail?.kind === "docker"
              ? dockerTitle(detail.project, detail.containers, detail.error)
              : menu === "pr"
                ? "Pull request"
                : menu === "python"
                  ? "Python"
                  : menu === "php"
                    ? "PHP"
                    : menu === "docker"
                      ? "Docker"
                      : "Time on this tab";
  const changes = answer?.t === "changes" ? answer : null;
  const added = changes?.files.reduce((n, f) => n + f.added, 0) ?? 0;
  const removed = changes?.files.reduce((n, f) => n + f.removed, 0) ?? 0;
  // the folder the sheet shows (while it loads: the pane's own, the ChangeFolderLoading board)
  const shownDir = dirs?.cwd ?? (answer ? null : (loc?.pane.cwd ?? null));
  // why a folder or branch pick is held (Claude or a program runs in the pane)
  const held = menu === "dirs" ? blocked("cd") : menu === "branches" ? blocked("checkout") : menu === "python" || menu === "php" || menu === "docker" ? blocked("run") : null;
  // the header's line: the changes' counts; what a version or service pick runs
  const subtitle: ReactNode =
    menu === "dirs" || menu === "branches" ? undefined : menu === "python" || menu === "php" ? (
      `Pick a version for this shell · runs rift-use in ${where}`
    ) : menu === "docker" ? (
      `Tap a service to follow its logs · runs docker compose logs in ${where}`
    ) : menu === "pr" ? (
      "Opens in your browser."
    ) : detail?.kind === "elapsed" ? (
      elapsedBody(detail.line)
    ) : changes ? (
      changes.branch === null ? (
        "Not a git repository"
      ) : (
        // Stitch top-bar-changes: `3 files · +23 −2`, the counts in their colours
        <>
          {changes.files.length} {changes.files.length === 1 ? "file" : "files"}
          {changes.files.length > 0 ? (
            <>
              {" · "}
              <Text style={styles.added}>+{added}</Text> <Text style={styles.removed}>−{removed}</Text>
            </>
          ) : null}
        </>
      )
    ) : undefined;

  const reset = async () => {
    const current = scope.capture();
    setSending(true);
    setError(null);
    const r = await fleet.resetElapsed(key, paneId);
    setSending(false);
    if (!current()) return;
    if (r.ok) {
      AccessibilityInfo.announceForAccessibility("Time on this tab reset");
      if (scope.leave()) router.back();
    } else setError(r.message);
  };

  /** The menus of the pull request, interpreter, Docker and Time on tab chips (feature `prompt_chips`). */
  const detailList = (a: ChipMsg) => {
    if (a.kind === "pr") {
      return (
        <RowStack>
          <MenuRow
            leading={<RowGlyph name="link" />}
            label="Open on GitHub"
            labelMono={false}
            chevron
            spoken={`Open pull request ${a.number} in the browser`}
            disabled={!isPrUrl(a.url)}
            onPress={() => void Linking.openURL(a.url)}
          />
        </RowStack>
      );
    }
    if (a.kind === "python" || a.kind === "php") {
      const rows = versionRows(a.versions, "");
      if (rows.length === 0) return <Empty>{a.kind === "php" ? "No PHP installs found (Homebrew, phpenv, asdf, mise)" : "No Python installs found (pyenv, Homebrew, asdf, mise)"}</Empty>;
      // the Python board: the version, its source at the end; the current one "✓ current · Homebrew" in green
      return (
        <RowStack>
          {rows.map((r) => (
            <MenuRow
              key={`${r.label}\n${r.source}`}
              label={r.label}
              labelMono={false}
              right={<RowValue color={r.current ? colors.success : undefined}>{r.current ? `✓ current · ${r.source}` : r.source}</RowValue>}
              current={r.current}
              spoken={r.current ? `${r.label}, current version, ${r.source}` : `Switch to ${a.kind === "php" ? "PHP" : "Python"} ${r.label} from ${r.source}`}
              disabled={!operate || sending || !!held || r.current || r.command === null}
              onPress={() => r.command && void act({ kind: "run", command: r.command })}
            />
          ))}
        </RowStack>
      );
    }
    if (a.kind === "docker") {
      if (a.error) return <Empty>{a.error}</Empty>;
      const rows = containerRows(a.containers);
      if (rows.length === 0) return <Empty>No containers: docker compose up</Empty>;
      // the Docker board: the service (muted when stopped), its ports and uptime under it, the health at the end, a ›
      return (
        <RowStack>
          {rows.map((r) => (
            <MenuRow
              key={r.service}
              label={r.service}
              labelColor={r.running ? undefined : colors.textMuted}
              sub={r.detail}
              right={r.health ? <RowValue color={colors[r.health.color]}>{r.health.word}</RowValue> : undefined}
              chevron={r.command !== null}
              spoken={`${r.service}, ${r.running ? "running" : "stopped"}, ${r.detail}${r.health ? `, ${r.health.word}` : ""}: follow its logs`}
              disabled={!operate || sending || !!held || r.command === null}
              onPress={() => r.command && void act({ kind: "run", command: r.command })}
            />
          ))}
        </RowStack>
      );
    }
    return (
      <RowStack>
        <MenuRow
          label="Reset"
          labelMono={false}
          labelColor={colors.error}
          spoken="Reset the time on this tab to zero"
          disabled={!operate || sending}
          onPress={() => void reset()}
        />
      </RowStack>
    );
  };

  const list = () => {
    if (!answer) return null;
    if (answer.t === "chip") return detailList(answer);
    if (answer.t === "dirs") {
      const rows = dirRows(answer.parent, answer.dirs, query);
      if (rows.length === 0) return <Empty>{query ? "No matches" : "No folders here"}</Empty>;
      // Stitch top-bar-change-folder: `..` with the parent's path at its end, then the folders, each a ›
      const cwd = answer.cwd ?? "";
      return (
        <RowStack>
          {rows.map((d) => {
            const up = d === "..";
            const here = browses && !up && childPath(cwd, d) === home;
            return (
              <MenuRow
                key={d}
                leading={<RowGlyph name={up ? "chevronUp" : "folder"} />}
                label={d}
                right={here ? <RowValue>you are here</RowValue> : up && cwd.startsWith("/") ? <RowValue mono>{tildePath(parentPath(cwd), userHome)}</RowValue> : undefined}
                chevron={!up && !here}
                spoken={
                  browses
                    ? up
                      ? `Parent folder: open ${tildePath(parentPath(cwd), userHome)}`
                      : `Open ${d}${here ? ", the pane is here" : ""}`
                    : up
                      ? "cd .. (parent folder)"
                      : `cd into ${d}`
                }
                // browsing works while a program runs; without browsing a pick is a cd, held then
                disabled={!operate || sending || opening || (!browses && !!held)}
                onPress={() => void (browses ? openFolder(up ? parentPath(cwd) : childPath(cwd, d)) : act({ kind: "cd", name: d }))}
              />
            );
          })}
        </RowStack>
      );
    }
    if (answer.t === "branches") {
      if (answer.current === null && answer.branches.length === 0) return <Empty>Not a git repository</Empty>;
      const rows = branchRows(answer.branches, query);
      if (rows.length === 0) return <Empty>No matches</Empty>;
      // Stitch top-bar-switch-branch: "Create <typed>" first, then the branches; the current one on
      // the accent's tint with a ✓ (and how far it is ahead or behind), the others a tap from checkout
      const ordered = [...rows.filter((b) => b.create), ...rows.filter((b) => !b.create)];
      const git = loc?.pane.git ?? null;
      const ahead = git && git.branch === answer.current ? [git.ahead > 0 ? `↑${git.ahead}` : null, git.behind > 0 ? `↓${git.behind}` : null].filter(Boolean).join(" ") : "";
      return (
        <RowStack>
          {ordered.map((b) => {
            const current = !b.create && b.name === answer.current;
            return (
              <MenuRow
                key={`${b.create ? "+" : ""}${b.name}`}
                leading={
                  b.create ? (
                    <View style={styles.createDisc}>
                      <Icon name="add" size={13} color={colors.onAccent} />
                    </View>
                  ) : (
                    <RowGlyph name="branch" tint={current ? colors.accent : colors.textMuted} />
                  )
                }
                label={
                  b.create ? (
                    <>
                      Create <Text style={[styles.mono, { color: colors.accent }]}>{b.name}</Text>
                    </>
                  ) : (
                    b.name
                  )
                }
                labelMono={!b.create}
                right={
                  current ? (
                    <View style={styles.currentEnd}>
                      {ahead ? <Text style={styles.ahead}>{ahead}</Text> : null}
                      <Icon name="check" size={14} color={colors.accent} />
                    </View>
                  ) : undefined
                }
                selected={current}
                spoken={b.create ? `Create branch ${b.name}: git checkout -b ${b.name}` : current ? `${b.name}, current branch${ahead ? `, ${ahead}` : ""}` : `git checkout ${b.name}`}
                disabled={!operate || sending || current || !!held}
                onPress={() => void act(b.create ? { kind: "create", branch: b.name } : { kind: "checkout", branch: b.name })}
              />
            );
          })}
        </RowStack>
      );
    }
    if (answer.branch === null) return null;
    if (answer.files.length === 0) return <Empty>No changes — working tree clean</Empty>;
    const staged = answer.files.filter((f) => f.staged);
    const unstaged = answer.files.filter((f) => !f.staged);
    const file = (f: ChangedFile) => {
      const st = STATUS[f.status] ?? STATUS.M!;
      return (
        <MenuRow
          key={`${f.staged}:${f.path}`}
          // Stitch top-bar-changes: the status letter on its tint, the path in mono (cut at its start), the counts, a ›
          leading={
            <View style={[styles.statusTile, { backgroundColor: colors.tints[st.tint] }]}>
              <Text style={[styles.status, { color: colors[st.color] }]}>{f.status}</Text>
            </View>
          }
          label={f.path}
          labelHead
          right={
            <Text style={styles.counts}>
              {/* a binary or mode-only change has no line counts: no "+0" */}
              {f.added > 0 ? <Text style={{ color: colors.success }}>+{f.added}</Text> : null}
              {f.added > 0 && f.removed > 0 ? " " : null}
              {f.removed > 0 ? <Text style={{ color: colors.error }}>−{f.removed}</Text> : null}
            </Text>
          }
          chevron
          spoken={`${f.path}, ${st.word}, ${f.added} added, ${f.removed} removed${f.staged ? ", staged" : ""}: show diff`}
          onPress={() =>
            router.push({
              pathname: "/diff",
              params: {
                key,
                pane: String(paneId),
                path: f.path,
                staged: f.staged ? "1" : "0",
                status: f.status,
                added: String(f.added),
                removed: String(f.removed),
              },
            })
          }
        />
      );
    };
    // one list; Staged and Changes headings only when both hold files
    if (staged.length === 0 || unstaged.length === 0) return <RowStack>{answer.files.map(file)}</RowStack>;
    return (
      <>
        <Text style={styles.groupTitle} accessibilityRole="header">{`Staged · ${staged.length}`}</Text>
        <RowStack>{staged.map(file)}</RowStack>
        <Text style={styles.groupTitle} accessibilityRole="header">{`Changes · ${unstaged.length}`}</Text>
        <RowStack>{unstaged.map(file)}</RowStack>
      </>
    );
  };

  const close = () => {
    if (scope.leave()) router.back();
  };

  // over the list: Change folder's folder (Stitch: the path in its field), the branch search, a search
  // over a long folder list; then why a pick cannot run (view only; Claude or a program in the pane)
  const longList = (dirs?.dirs.length ?? 0) > 10;
  const top =
    menu === "dirs" || menu === "branches" ? (
      <View style={styles.fieldGroup}>
        {menu === "dirs" ? (
          <View style={styles.path} accessible accessibilityLabel={shownDir ? `Folder ${tildePath(shownDir, userHome)}` : "Folder"}>
            <Icon name="folder" size={15} color={colors.accent} />
            <Text style={styles.pathText} numberOfLines={1} ellipsizeMode="head" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {shownDir ? tildePath(shownDir, userHome) : " "}
            </Text>
          </View>
        ) : null}
        {menu === "branches" || longList || query !== "" ? (
          <Field
            icon="search"
            value={query}
            onChangeText={setQuery}
            autoCapitalize="none"
            autoCorrect={false}
            spellCheck={false}
            mono={menu === "branches"}
            placeholder={menu === "dirs" ? "Search folders" : "Search or name a new branch"}
            label={menu === "dirs" ? "Search folders" : "Search branches"}
          />
        ) : null}
        {host && !operate ? <WarningText style={styles.line}>View only: this device cannot run commands here.</WarningText> : held && !browses ? (
          // Switch branch says why its rows are off; Change folder's "cd here" says it on the button
          <WarningText style={styles.line}>{held}</WarningText>
        ) : null}
      </View>
    ) : held && answer?.t === "chip" && (answer.kind === "python" || answer.kind === "php" || answer.kind === "docker") ? (
      <WarningText style={[styles.line, styles.heldLine]}>{held}</WarningText>
    ) : null;

  // Change folder: "cd here", the sheet's one action (R4), pinned at its foot: a cd to the folder shown
  // (not while the sheet shows the pane's own folder, nor while a program runs there: it says why)
  const footer =
    browses && dirs?.cwd ? (
      <Button
        label={held ?? "cd here"}
        accessibilityLabel={held ?? `cd ${tildePath(dirs.cwd, userHome)} in ${where}`}
        accessibilityHint={dirs.cwd === home && !held ? "The pane is already in this folder" : undefined}
        variant="primary"
        numberOfLines={1}
        disabled={sending || opening || !!held || dirs.cwd === home}
        onPress={() => void act({ kind: "cd", name: dirs.cwd! })}
      />
    ) : undefined;

  return (
    <SheetFrame
      board="folder"
      // Change folder keeps its board's height once it lists; every other menu (and a list loading) fits what it holds
      fit={menu !== "dirs" || !answer}
      title={title}
      subtitle={subtitle}
      subtitleMono={menu === "changes"}
      // the changes' counts on one line; what a menu runs and Time on this tab's sentence wrap to 2 (TimeOnTab, Docker)
      subtitleLines={menu === "changes" ? 1 : 2}
      onClose={close}
      footer={footer}
      bodyStyle={styles.body}
    >
      {top}
      {error ? <ErrorText style={styles.line}>{error}</ErrorText> : null}
      {!answer && !error ? (
        <View style={[styles.loading, menu === "dirs" && styles.loadingFolder]} accessible accessibilityLabel="Loading">
          <WaitCursor color={colors.accent} />
        </View>
      ) : null}
      {list()}
      {answer && "more" in answer && answer.more ? <Text style={styles.more}>Some were left out: the list holds 500 at most.</Text> : null}
    </SheetFrame>
  );
}

// R13: 16 pt margins, rows their own cards 8 apart (RowStack), radius 14
const useStyles = makeStyles((colors) => ({
  body: { paddingHorizontal: 16, gap: 0 },
  fieldGroup: { gap: 8, paddingBottom: 8 },
  line: { paddingHorizontal: 4 },
  heldLine: { paddingBottom: 8 },
  // Stitch top-bar-change-folder: the folder shown, in mono on the page's ground, 44 pt, radius 14
  path: { height: 44, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, borderRadius: 14, backgroundColor: colors.bg },
  pathText: { flex: 1, fontFamily: mono, color: colors.textBright, fontSize: 14 },
  // `note(..., size=12.5, pad="10px 24px")`
  more: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 12, paddingTop: 10 },
  loading: { paddingVertical: 30, alignItems: "center" },
  // ChangeFolderLoading: the sheet 420 pt tall while the folders load, the cursor 30 under the field
  loadingFolder: { minHeight: 266 },
  empty: { paddingVertical: 30, paddingHorizontal: 28, alignItems: "center" },
  emptyText: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 22, textAlign: "center" },
  // a row: 52 pt, 8 over and under, 14 in, 12 between
  row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 8, paddingHorizontal: 14 },
  pressed: { opacity: 0.7 },
  disabled: { opacity: 0.45 },
  faded: { opacity: 0.6 },
  text: { flex: 1, minWidth: 0 },
  label: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  mono: { fontFamily: mono },
  added: { fontFamily: ui(400), color: colors.success },
  removed: { fontFamily: ui(400), color: colors.error },
  sub: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17, marginTop: 2 },
  value: { fontFamily: mono, color: colors.textMuted, fontSize: 13, flexShrink: 1, maxWidth: "50%" },
  monoValue: { fontFamily: mono, fontSize: 12.5 },
  chevron: { width: 16, alignItems: "center" },
  // a group's caption in sentence case (R10): Geist 13, muted, 16 over, 8 under
  groupTitle: { fontFamily: ui(500), color: colors.textMuted, fontSize: 13, lineHeight: 17, paddingTop: 16, paddingBottom: 8, paddingHorizontal: 4 },
  // Create's round + on the accent (Stitch top-bar-switch-branch), 24 pt
  createDisc: { width: 24, height: 24, borderRadius: 12, backgroundColor: colors.accent, alignItems: "center", justifyContent: "center" },
  currentEnd: { flexDirection: "row", alignItems: "center", gap: 8 },
  ahead: { fontFamily: mono, color: colors.accent, fontSize: 12 },
  // the status letter on its tint: a 24 pt square, radius 6, JetBrains Mono 700
  statusTile: { width: 24, height: 24, borderRadius: 6, alignItems: "center", justifyContent: "center" },
  status: { fontFamily: monoBold, textAlign: "center", fontSize: 13 },
  counts: { fontFamily: mono, fontSize: 12 },
}));
