import { useActionScope } from "@/ui/useActionScope";
import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useState, type ReactNode } from "react";
import { AccessibilityInfo, Linking, Pressable, Text, View } from "react-native";
import { branchRows, childPath, chipCommand, dirRows, parentPath, splitPath, tildePath, type ChipAction } from "@/chips";
import { canOperate, hasFeature } from "@/fleet";
import { containerRows, dockerTitle, elapsedBody, isPrUrl, versionRows, type ChipOpen } from "@/promptChips";
import type { BranchesMsg, ChangedFile, ChangesMsg, ChipMsg, DirsMsg } from "@/protocol/types";
import { fleet, useApp, useLock } from "@/runtime";
import { findPane, paneTitle, tabTitle } from "@/topology";
import { Button } from "@/ui/Button";
import { Icon } from "@/ui/Icon";
import { Field } from "@/ui/Field";
import { ErrorText, Note, WarningText } from "@/ui/Notice";
import type { ColorName } from "@/ui/palette";
import { SheetFrame } from "@/ui/SheetFrame";
import { CardBox, CHEVRON, RowIcon } from "@/ui/Rows";
import { SectionTitle } from "@/ui/Screen";
import { WaitCursor } from "@/ui/StatusMark";
import { mono, monoBold, ui, makeStyles, useColors } from "@/ui/theme";

type Menu = ChipOpen;
type Answer = DirsMsg | BranchesMsg | ChangesMsg | ChipMsg;
const MENUS: readonly Menu[] = ["dirs", "branches", "changes", "pr", "python", "php", "docker", "elapsed"];

// a changed file's status letter in its colour (the Changes board: A green, M amber, D red, ? muted)
const STATUS: Record<string, { word: string; color: ColorName }> = {
  M: { word: "modified", color: "warning" },
  A: { word: "added", color: "success" },
  D: { word: "deleted", color: "error" },
  R: { word: "renamed", color: "accent" },
  C: { word: "copied", color: "accent" },
  T: { word: "type changed", color: "warning" },
  "?": { word: "untracked", color: "textMuted" },
  U: { word: "conflicted", color: "error" },
};

/**
 * One row of a chip menu (the boards' `.row` in a `.list`): 52 pt, 8 over and under, 14 in, 12
 * between; what leads it (a 30 pt tile, a status letter), the label (JetBrains Mono for a folder,
 * a branch, a file, a service; Geist for words), a line under it, a value at its end, then a ›.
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
  first,
  disabled,
  spoken,
  onPress,
}: {
  leading?: ReactNode;
  label: string;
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
  first: boolean;
  disabled?: boolean;
  spoken: string;
  onPress: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spoken}
      accessibilityState={{ disabled: !!disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [styles.row, !first && styles.divider, pressed && styles.pressed, faded ? styles.faded : disabled && !current && styles.disabled]}
    >
      {leading}
      <View style={styles.text}>
        <Text style={[styles.label, labelMono && styles.mono, labelColor ? { color: labelColor } : null]} numberOfLines={1}>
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
  );
}

/** A row's value at its end (the boards' `.v`: Geist 14, muted unless coloured). */
function RowValue({ children, color }: { children: string; color?: string }) {
  const styles = useStyles();
  return (
    <Text style={[styles.value, color ? { color } : null]} numberOfLines={1}>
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
 * A prompt chip's menu (the ChangeFolder*, ChangeBranch*, Changes*, PullRequest, Python*, Php,
 * Docker* and TimeOnTab boards): what the desktop's chip opens. A folder or branch runs `cd` /
 * `git checkout` in the pane through Run (the Confirm sheet first with Ask before running on); a
 * changed file opens its diff.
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
  const loc = host ? findPane(host.windows, paneId) : null;
  // the boards' "runs rift-use in api": the tab; its pane too only where the tab is split
  const where = loc ? (loc.tab.panes.length > 1 ? paneTitle(loc) : tabTitle(loc.tab)) : "this pane";
  const operate = host ? canOperate(host) : false;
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
      AccessibilityInfo.announceForAccessibility(`Showing ${r.msg.cwd ? tildePath(r.msg.cwd) : "the folder"}`);
    } else setError(r.message);
  };

  const act = async (action: ChipAction) => {
    const current = scope.capture();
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
        ? "Change branch"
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
  // what a pick runs, under the field (Change folder: the cd line once it browses away from the pane's folder)
  const runs = menu === "dirs" ? (browses ? "Tap a folder to open it; cd when you are there." : `A folder runs cd in ${where}.`) : menu === "branches" ? `A branch runs git checkout in ${where}.` : null;
  const branches = answer?.t === "branches" ? answer : null;
  // the header's line: the folder the sheet shows; the branch, in green; the changes' counts; what a pick runs
  const subtitle: ReactNode =
    menu === "dirs" ? (
      // while the list loads: the pane's own folder (the ChangeFolderLoading board)
      (dirs?.cwd ?? (answer ? null : loc?.pane.cwd)) ? tildePath((dirs?.cwd ?? loc?.pane.cwd)!) : undefined
    ) : menu === "branches" ? (
      branches?.current ?? undefined
    ) : menu === "python" || menu === "php" ? (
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
        // `main · 4 files · +62 −90`: the branch in mono, the counts in their colours
        <>
          <Text style={styles.mono}>{changes.branch}</Text> · {changes.files.length} {changes.files.length === 1 ? "file" : "files"}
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
        <CardBox>
          <MenuRow
            first
            leading={<RowIcon name="link" />}
            label="Open on GitHub"
            labelMono={false}
            chevron
            spoken={`Open pull request ${a.number} in the browser`}
            disabled={!isPrUrl(a.url)}
            onPress={() => void Linking.openURL(a.url)}
          />
        </CardBox>
      );
    }
    if (a.kind === "python" || a.kind === "php") {
      const rows = versionRows(a.versions, "");
      if (rows.length === 0) return <Empty>{a.kind === "php" ? "No PHP installs found (Homebrew, phpenv, asdf, mise)" : "No Python installs found (pyenv, Homebrew, asdf, mise)"}</Empty>;
      // the Python board: the version, its source at the end; the current one "✓ current · Homebrew" in green
      return (
        <CardBox>
          {rows.map((r, i) => (
            <MenuRow
              key={`${r.label}\n${r.source}`}
              first={i === 0}
              label={r.label}
              labelMono={false}
              right={<RowValue color={r.current ? colors.success : undefined}>{r.current ? `✓ current · ${r.source}` : r.source}</RowValue>}
              current={r.current}
              spoken={r.current ? `${r.label}, current version, ${r.source}` : `Switch to ${a.kind === "php" ? "PHP" : "Python"} ${r.label} from ${r.source}`}
              disabled={!operate || sending || r.current || r.command === null}
              onPress={() => r.command && void act({ kind: "run", command: r.command })}
            />
          ))}
        </CardBox>
      );
    }
    if (a.kind === "docker") {
      if (a.error) return <Empty>{a.error}</Empty>;
      const rows = containerRows(a.containers);
      if (rows.length === 0) return <Empty>No containers: docker compose up</Empty>;
      // the Docker board: the service (muted when stopped), its ports and uptime under it, the health at the end, a ›
      return (
        <CardBox>
          {rows.map((r, i) => (
            <MenuRow
              key={r.service}
              first={i === 0}
              label={r.service}
              labelColor={r.running ? undefined : colors.textMuted}
              sub={r.detail}
              right={r.health ? <RowValue color={colors[r.health.color]}>{r.health.word}</RowValue> : undefined}
              chevron={r.command !== null}
              spoken={`${r.service}, ${r.running ? "running" : "stopped"}, ${r.detail}${r.health ? `, ${r.health.word}` : ""}: follow its logs`}
              disabled={!operate || sending || r.command === null}
              onPress={() => r.command && void act({ kind: "run", command: r.command })}
            />
          ))}
        </CardBox>
      );
    }
    return (
      <CardBox>
        <MenuRow
          first
          label="Reset"
          labelMono={false}
          labelColor={colors.error}
          spoken="Reset the time on this tab to zero"
          disabled={!operate || sending}
          onPress={() => void reset()}
        />
      </CardBox>
    );
  };

  const list = () => {
    if (!answer) return null;
    if (answer.t === "chip") return detailList(answer);
    if (answer.t === "dirs") {
      const rows = dirRows(answer.parent, answer.dirs, query);
      if (rows.length === 0) return <Empty>{query ? "No matches" : "No folders here"}</Empty>;
      // the Change folder board: a folder tile, the name in mono, "you are here" or a ›
      const cwd = answer.cwd ?? "";
      return (
        <CardBox>
          {rows.map((d, i) => {
            const here = browses && d !== ".." && childPath(cwd, d) === home;
            return (
              <MenuRow
                key={d}
                first={i === 0}
                leading={<RowIcon name={d === ".." ? "chevronUp" : "folder"} />}
                label={d === ".." ? "Parent folder" : d}
                labelMono={d !== ".."}
                right={here ? <RowValue>you are here</RowValue> : undefined}
                chevron={d !== ".." && !here}
                spoken={
                  browses
                    ? d === ".."
                      ? `Parent folder: open ${tildePath(parentPath(cwd))}`
                      : `Open ${d}${here ? ", the pane is here" : ""}`
                    : d === ".."
                      ? "cd .. (parent folder)"
                      : `cd into ${d}`
                }
                disabled={!operate || sending || opening}
                onPress={() => void (browses ? openFolder(d === ".." ? parentPath(cwd) : childPath(cwd, d)) : act({ kind: "cd", name: d }))}
              />
            );
          })}
        </CardBox>
      );
    }
    if (answer.t === "branches") {
      if (answer.current === null && answer.branches.length === 0) return <Empty>Not a git repository</Empty>;
      const rows = branchRows(answer.branches, query);
      if (rows.length === 0) return <Empty>No matches</Empty>;
      // the Change branch board: a green branch tile, the name in mono; the current one faded with
      // "✓ current", the others a ›; a new name first: "+ Create branch “x”" in the accent
      return (
        <CardBox>
          {rows.map((b, i) => {
            const current = !b.create && b.name === answer.current;
            return (
              <MenuRow
                key={`${b.create ? "+" : ""}${b.name}`}
                first={i === 0}
                leading={<RowIcon name={b.create ? "add" : "branch"} tint={b.create ? undefined : colors.success} />}
                label={b.create ? `Create branch “${b.name}”` : b.name}
                labelMono={!b.create}
                labelColor={b.create ? colors.accent : undefined}
                right={current ? <RowValue color={colors.success}>✓ current</RowValue> : undefined}
                chevron={!b.create && !current}
                faded={current}
                spoken={b.create ? `Create branch ${b.name}: git checkout -b ${b.name}` : current ? `${b.name}, current branch` : `git checkout ${b.name}`}
                disabled={!operate || sending || current}
                onPress={() => void act(b.create ? { kind: "create", branch: b.name } : { kind: "checkout", branch: b.name })}
              />
            );
          })}
        </CardBox>
      );
    }
    if (answer.branch === null) return null;
    if (answer.files.length === 0) return <Empty>No changes — working tree clean</Empty>;
    const group = (title: string, files: ChangedFile[]) =>
      files.length === 0 ? null : (
        <View key={title}>
          {/* the board's `.lab`: STAGED 1, 18 pt over, 8 under */}
          <SectionTitle style={styles.groupTitle}>{`${title} ${files.length}`}</SectionTitle>
          <CardBox>
            {files.map((f, i) => {
              const { name, folder } = splitPath(f.path);
              const st = STATUS[f.status] ?? STATUS.M!;
              return (
                <MenuRow
                  key={`${f.staged}:${f.path}`}
                  first={i === 0}
                  leading={<Text style={[styles.status, { color: colors[st.color] }]}>{f.status}</Text>}
                  label={name}
                  sub={folder || "./"}
                  subMono
                  right={
                    // the board's counts: both sides, +a green, −r red
                    <Text style={styles.counts}>
                      <Text style={{ color: colors.success }}>+{f.added}</Text> <Text style={{ color: colors.error }}>−{f.removed}</Text>
                    </Text>
                  }
                  chevron
                  spoken={`${name}${folder ? ` in ${folder}` : ""}, ${st.word}, ${f.added} added, ${f.removed} removed${f.staged ? ", staged" : ""}: show diff`}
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
            })}
          </CardBox>
        </View>
      );
    return (
      <>
        {group("Staged", answer.files.filter((f) => f.staged))}
        {group("Changes", answer.files.filter((f) => !f.staged))}
      </>
    );
  };

  const close = () => {
    if (scope.leave()) router.back();
  };

  // the field over a folder or branch list (shown while it loads too), then what a pick runs or
  // why it cannot (view only, amber)
  const search =
    menu === "dirs" || menu === "branches" ? (
      <View style={styles.fieldGroup}>
        <Field
          icon="search"
          value={query}
          onChangeText={setQuery}
          autoCapitalize="none"
          autoCorrect={false}
          spellCheck={false}
          placeholder={menu === "dirs" ? "Search folders" : "Search or name a new branch"}
          label={menu === "dirs" ? "Search folders" : "Search branches"}
        />
        {host && !operate ? (
          <WarningText style={styles.line}>View only: this device cannot run commands here.</WarningText>
        ) : runs && answer ? (
          <Note style={styles.line}>
            <Text style={styles.lineText}>{runs}</Text>
          </Note>
        ) : null}
      </View>
    ) : null;

  // Change folder browsed away from the pane's folder: one cd to where the sheet is
  const footer =
    browses && dirs?.cwd && dirs.cwd !== home ? (
      <Button
        label={`cd ${tildePath(dirs.cwd)}`}
        accessibilityLabel={`cd ${tildePath(dirs.cwd)} in ${where}`}
        variant="primary"
        numberOfLines={1}
        disabled={sending || opening}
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
      subtitleMono={menu === "dirs" || menu === "branches"}
      // a folder or a branch on one line, cut; what a menu runs and Time on this tab's sentence wrap to 2 (TimeOnTab, Docker)
      subtitleLines={menu === "dirs" || menu === "branches" ? 1 : 2}
      subtitleColor={menu === "branches" ? colors.success : undefined}
      onClose={close}
      footer={footer}
      bodyStyle={styles.body}
    >
      {search}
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

const useStyles = makeStyles((colors) => ({
  // the boards' lists 12 pt in from the sheet's edge; a line under the field 20 in (8 more)
  body: { paddingHorizontal: 12, gap: 0 },
  fieldGroup: { gap: 8, paddingBottom: 8 },
  line: { paddingHorizontal: 8 },
  lineText: { fontFamily: ui(400), fontSize: 13, lineHeight: 18 },
  // `note(..., size=12.5, pad="10px 24px")`
  more: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 12, paddingTop: 10 },
  loading: { paddingVertical: 30, alignItems: "center" },
  // ChangeFolderLoading: the sheet 420 pt tall while the folders load, the cursor 30 under the field
  loadingFolder: { minHeight: 266 },
  empty: { paddingVertical: 30, paddingHorizontal: 28, alignItems: "center" },
  emptyText: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 22, textAlign: "center" },
  // `.row`: 52 pt, 8 over and under, 14 in, 12 between, a line over every row but the first
  row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 8, paddingHorizontal: 14 },
  divider: { borderTopWidth: 1, borderTopColor: colors.soft },
  pressed: { opacity: 0.7 },
  disabled: { opacity: 0.45 },
  faded: { opacity: 0.6 },
  text: { flex: 1, minWidth: 0 },
  label: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  mono: { fontFamily: mono },
  added: { fontFamily: ui(400), color: colors.success },
  removed: { fontFamily: ui(400), color: colors.error },
  sub: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17, marginTop: 2 },
  value: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14, flexShrink: 0 },
  chevron: { width: 16, alignItems: "center" },
  groupTitle: { paddingTop: 18, paddingBottom: 8, paddingHorizontal: 8 },
  // the board's status letter: 18 wide, JetBrains Mono 700
  status: { fontFamily: monoBold, width: 18, textAlign: "center", fontSize: 14 },
  counts: { fontFamily: mono, fontSize: 12 },
}));
