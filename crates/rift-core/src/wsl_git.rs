//! The review of a repository inside a WSL distribution, through the
//! distribution's own `git`: to Windows those files have another owner and no
//! mode bits, so git2 refuses the repository or misreads it.
//!
//! One `sh` per question. Its script goes in on standard input, so no path
//! has to survive `wsl.exe`'s own argument handling. The diffs come back as
//! patch text that git2 parses, so files, hunks and their identity are the
//! same as for any other repository.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::review::{self, Base, BaseInfo, FileDiff, HunkId, Op, Review};
use crate::shell_quote::posix;

/// Longest a read or a write of the index may take.
const LIMIT: Duration = Duration::from_secs(30);
/// Most bytes read of one answer.
const MAX_OUTPUT: usize = 64 << 20;
/// Most bytes read of the names of ignored files.
const MAX_IGNORED: usize = 4 << 20;
/// Longest a new worktree may take: it checks out every file.
const WORKTREE_LIMIT: Duration = Duration::from_secs(600);
/// Most bytes read of git's link files (one path).
const MAX_LINK: u64 = 64 << 10;

/// `g`: git as every script here calls it. The options undo what a user's
/// configuration would change in the output.
const PRELUDE: &str = r#"
command -v git >/dev/null || { echo 'git is not installed in this distribution' >&2; exit 1; }
g() { git --no-optional-locks --literal-pathspecs -c core.quotePath=true -c diff.relative=false -c diff.suppressBlankEmpty=false -c apply.ignoreWhitespace=no "$@"; }
d() { g diff --no-ext-diff --no-textconv --no-color --no-renames --src-prefix=a/ --dst-prefix=b/ -U3 --inter-hunk-context=0 --full-index --submodule=short --diff-filter=u -O/dev/null "$@"; }
b() { printf '\0%s\0' "$B"; }
"#;

/// A copy of the index where untracked files are to be added, so one diff
/// holds them too; the repository's own index is not written.
const SCRATCH_INDEX: &str = r#"
T=$(mktemp -d) || exit 1
trap 'rm -rf "$T"' EXIT
I=$(g rev-parse --git-path index) || exit 1
[ ! -f "$I" ] || cp -p "$I" "$T/index" || exit 1
g ls-files -o --exclude-standard -z -- "$@" >"$T/untracked" || exit 1
tr '\0\n' '\n\0' <"$T/untracked" | grep -v '/$' | head -n "$M" | tr '\n\0' '\0\n' >"$T/add"
[ ! -s "$T/add" ] || GIT_INDEX_FILE=$T/index g add -N --ignore-errors --pathspec-from-file=- --pathspec-file-nul <"$T/add" 2>/dev/null || :
"#;

/// The repository's `git`.
pub(crate) struct Git {
    root: PathBuf,
    /// The start of a command that runs a program in `root`.
    start: fn(&Path) -> Option<Command>,
}

/// The repository of a distribution that holds `dir`: `None` when `dir` is
/// not in a distribution, `Some(None)` when it is in no repository.
pub(crate) fn discover(dir: &Path) -> Option<Option<Git>> {
    if !crate::wsl::is_local_share(&dir.to_string_lossy()) {
        return None;
    }
    let root = dir.ancestors().find(|d| d.join(".git").exists());
    Some(root.map(|root| Git {
        root: root.to_path_buf(),
        start: crate::wsl::command_in,
    }))
}

/// [`discover`] for a known working directory.
pub(crate) fn at(root: &Path) -> Option<Git> {
    crate::wsl::is_local_share(&root.to_string_lossy()).then(|| Git {
        root: root.to_path_buf(),
        start: crate::wsl::command_in,
    })
}

impl Git {
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Run `script` in the repository with `input` on its standard input.
    /// Ok: its output. Err: what it said.
    fn sh(&self, script: &str, input: &[u8], limit: Duration) -> Result<Vec<u8>, String> {
        let mut cmd = (self.start)(&self.root).ok_or("not in a WSL distribution")?;
        let mut stdin = format!("unset IFS\nset +f\n{script}").into_bytes();
        // no quotes in the argument (see `wsl::START`): without splitting
        // and globbing the script stays one word
        // `dd` a byte at a time leaves the input after the script unread; a
        // `head -c` may read ahead (macOS's does)
        let read = format!(
            "set -f;IFS=;eval $(dd bs=1 count={} 2>/dev/null)",
            stdin.len()
        );
        cmd.args(["sh", "-c", &read]);
        stdin.extend_from_slice(input);
        let out =
            crate::process::output(&mut cmd, Some(&stdin), limit, MAX_OUTPUT).map_err(|e| {
                if e.kind() == std::io::ErrorKind::TimedOut {
                    format!("git took over {}s; stopped", limit.as_secs())
                } else {
                    format!("could not run WSL: {e}")
                }
            })?;
        if out.status.success() {
            return Ok(out.stdout);
        }
        let said = if out.stderr.iter().all(u8::is_ascii_whitespace) {
            &out.stdout
        } else {
            &out.stderr
        };
        let said = String::from_utf8_lossy(said).trim().to_string();
        Err(if said.is_empty() {
            "git failed".into()
        } else {
            said
        })
    }

    /// The parts of `script`'s output, which it separates with `b`. The last
    /// one must be there: an answer cut at [`MAX_OUTPUT`] is an error.
    fn parts(&self, script: &str, args: &[&str]) -> Result<Vec<Vec<u8>>, String> {
        let mark = boundary();
        let set = args.iter().map(|a| posix(a)).collect::<Vec<_>>().join(" ");
        let script = format!("B={mark}\nset -- {set}\n{PRELUDE}{script}\nb\n");
        let out = self.sh(&script, &[], LIMIT)?;
        let mark = format!("\0{mark}\0").into_bytes();
        let mut parts = split(&out, &mark);
        // after the last mark there is nothing
        if parts.len() < 2 || parts.pop().is_some_and(|rest| !rest.is_empty()) {
            return Err("too many changes to show".into());
        }
        Ok(parts)
    }

    pub(crate) fn load(
        &self,
        base: Base,
        sources: bool,
        max_files: usize,
    ) -> Result<Review, String> {
        let against = match base {
            Base::Uncommitted => None,
            Base::Branch(name) => Some(name),
            Base::DefaultBranch => Some(
                default_branch(&self.refs()?)
                    .ok_or("no default branch (no origin/HEAD, main or master)")?,
            ),
        };
        let limit = max_files.min(1_000_000);
        let base = match &against {
            None => "O=\n".to_string(),
            Some(name) => format!(
                r#"N={}
O=$(g rev-parse -q --verify "refs/heads/$N^{{commit}}" || g rev-parse -q --verify "refs/remotes/$N^{{commit}}") || {{ echo "branch $N not found" >&2; exit 1; }}
g rev-parse -q --verify HEAD >/dev/null || {{ echo 'no commits yet' >&2; exit 1; }}
O=$(g merge-base "$O" HEAD) || {{ echo "$N shares no history with HEAD" >&2; exit 1; }}
"#,
                posix(name)
            ),
        };
        // a folder that is ignored whole is one name, and is not read
        let ignored = if sources {
            format!(
                "g ls-files -o -i --exclude-standard --directory -z 2>/dev/null | head -c {MAX_IGNORED}; "
            )
        } else {
            String::new()
        };
        let parts = self.parts(
            &format!(
                r#"M={limit}
{base}{SCRATCH_INDEX}
printf %s "$O"; b
g symbolic-ref -q --short HEAD; b
g rev-parse -q --verify HEAD; b
g diff --name-only --diff-filter=U -z || exit 1; b
cat "$T/untracked"; b
{ignored}b
g for-each-ref --format='%(refname)%09%(symref)' refs/heads refs/remotes; b
[ -n "$O" ] || d --cached || exit 1; b
GIT_INDEX_FILE=$T/index d $O || exit 1"#
            ),
            &[],
        )?;
        let [
            base,
            head,
            commit,
            unmerged,
            untracked,
            ignored,
            refs,
            staged,
            unstaged,
        ] = parts.as_slice()
        else {
            return Err("git gave no answer".into());
        };
        let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
        let commit = text(commit);
        let branch = match text(head) {
            _ if commit.is_empty() => "(no commits)".to_string(),
            name if name.is_empty() => commit.chars().take(7).collect(),
            name => name,
        };
        let unmerged = names(unmerged);
        let untracked = names(untracked);
        let mut staged = self.files(staged, &unmerged, &[], max_files)?;
        let mut unstaged = self.files(
            unstaged,
            &unmerged,
            &untracked,
            max_files.saturating_sub(staged.len()),
        )?;
        if sources {
            self.add_blobs(&mut staged)?;
            for (f, _) in unstaged.iter_mut().filter(|(f, _)| has_source(f)) {
                f.source = review::file_lines(&self.root.join(&f.path));
            }
        }
        let files = |v: Vec<(FileDiff, _)>| v.into_iter().map(|(f, _)| f).collect();
        let refs = parse_refs(refs);
        Ok(Review {
            root: self.root.clone(),
            branch,
            staged: files(staged),
            unstaged: files(unstaged),
            base: against.map(|name| BaseInfo {
                name,
                merge_base: text(base),
            }),
            branches: Some((default_branch(&refs), branch_names(&refs))),
            // a name cut at the limit has no end
            ignored: sources.then(|| {
                let whole = ignored.iter().rposition(|b| *b == 0).unwrap_or(0);
                names(&ignored[..whole]).into_iter().collect()
            }),
        })
    }

    /// The files of a patch, each with its new side's blob.
    fn files(
        &self,
        patch: &[u8],
        unmerged: &[String],
        untracked: &[String],
        max: usize,
    ) -> Result<Vec<(FileDiff, git2::Oid)>, String> {
        let mut out = parse_patch(patch)?;
        out.retain(|(f, _)| !unmerged.contains(&f.path));
        let new: HashSet<&str> = untracked.iter().map(String::as_str).collect();
        let mut listed = HashSet::new();
        for (f, _) in &mut out {
            if new.contains(f.path.as_str()) {
                f.status = '?';
                listed.insert(f.path.clone());
            }
        }
        // a conflict has no two sides to diff; a repository in this one and
        // a file git could not read have a name alone
        let bare = untracked
            .iter()
            .filter(|p| !listed.contains(*p))
            .map(|p| (p, '?'))
            .chain(unmerged.iter().map(|p| (p, 'U')));
        for (path, status) in bare {
            out.push((named(path, status), git2::Oid::ZERO_SHA1));
        }
        out.sort_by(|(a, _), (b, _)| a.path.as_bytes().cmp(b.path.as_bytes()));
        out.truncate(max);
        Ok(out)
    }

    /// The new sides of staged changes, which are in the object store.
    fn add_blobs(&self, files: &mut [(FileDiff, git2::Oid)]) -> Result<(), String> {
        let wanted: Vec<_> = files.iter_mut().filter(|(f, _)| has_source(f)).collect();
        if wanted.is_empty() {
            return Ok(());
        }
        let ids: String = wanted.iter().map(|(_, id)| format!("{id}\n")).collect();
        let script = format!("{PRELUDE}\ng cat-file --batch");
        let out = self.sh(&script, ids.as_bytes(), LIMIT)?;
        let mut rest = out.as_slice();
        for (f, _) in wanted {
            // `<id> <type> <size>`, the content, a newline
            let Some(eol) = rest.iter().position(|b| *b == b'\n') else {
                break;
            };
            let head = String::from_utf8_lossy(&rest[..eol]).into_owned();
            rest = &rest[eol + 1..];
            let mut words = head.split(' ').skip(1);
            let (kind, size) = (words.next(), words.next().and_then(|n| n.parse().ok()));
            let Some(size) = size.filter(|n: &usize| *n < rest.len()) else {
                continue; // `<id> missing`
            };
            if kind == Some("blob") {
                f.source = review::source_lines(&rest[..size]);
            }
            rest = &rest[size + 1..];
        }
        Ok(())
    }

    /// The patch of `path` alone, untracked or not, and what it says.
    fn one(&self, path: &str, staged: bool) -> Result<(Vec<u8>, Option<FileDiff>), String> {
        let diff = if staged {
            "d --cached -- \"$1\""
        } else {
            "GIT_INDEX_FILE=$T/index d -- \"$1\""
        };
        let parts = self.parts(
            &format!(
                "M=1\n{SCRATCH_INDEX}\ng diff --name-only --diff-filter=U -z -- \"$1\"; b\n\
                 cat \"$T/untracked\"; b\n{diff} || exit 1"
            ),
            &[path],
        )?;
        let [unmerged, untracked, patch] = parts.as_slice() else {
            return Err("git gave no answer".into());
        };
        let untracked = if staged { Vec::new() } else { names(untracked) };
        let file = self
            .files(patch, &names(unmerged), &untracked, usize::MAX)?
            .into_iter()
            .map(|(f, _)| f)
            .find(|f| f.path == path);
        Ok((patch.clone(), file))
    }

    pub(crate) fn load_file(&self, path: &str, staged: bool) -> Result<Option<FileDiff>, String> {
        Ok(self.one(path, staged)?.1)
    }

    pub(crate) fn apply(&self, op: Op, path: &str, hunk: Option<HunkId>) -> Result<(), String> {
        match hunk {
            None => self.apply_file(op, path),
            Some(id) => self.apply_hunk(op, path, id),
        }
    }

    fn apply_file(&self, op: Op, path: &str) -> Result<(), String> {
        let act = match op {
            Op::Stage => r#"g update-index --add --remove -- "$1""#,
            Op::Unstage => {
                r#"if g rev-parse -q --verify HEAD >/dev/null; then g reset -q -- "$1"
else g update-index --force-remove -- "$1"; fi"#
            }
            // a folder in the file's place may hold work git does not list
            Op::Revert => {
                r#"[ -z "$(g ls-files -u -- "$1")" ] || { echo 'merge conflict: resolve it instead of reverting' >&2; exit 1; }
[ ! -d "$1" ] || [ -L "$1" ] || { echo 'not reverting a directory; delete it yourself' >&2; exit 1; }
if [ -n "$(g ls-files -- "$1")" ]; then g checkout-index -f -u -- "$1"
else rm -- "./$1"; fi"#
            }
        };
        let script = format!("set -- {}\n{PRELUDE}{act}", posix(path));
        self.sh(&script, &[], LIMIT).map(drop)
    }

    /// The hunk as the panel showed it, found in a diff made now and applied
    /// as a patch of its own: git refuses it when the text around has moved
    /// on since that diff.
    fn apply_hunk(&self, op: Op, path: &str, id: HunkId) -> Result<(), String> {
        let (patch, file) = self.one(path, op == Op::Unstage)?;
        let moved = || "the change moved; refreshed".to_string();
        let file = file.ok_or_else(moved)?;
        let at = file
            .hunks
            .iter()
            .position(|h| h.id == id)
            .ok_or_else(moved)?;
        if file.hunks[at].partial {
            return Err(review::cut_hunk());
        }
        let patch = single_hunk(&patch, at).ok_or_else(moved)?;
        let how = match op {
            Op::Stage => "--cached",
            Op::Unstage => "--cached -R",
            Op::Revert => "-R",
        };
        let script = format!("{PRELUDE}g apply --whitespace=nowarn {how} -");
        self.sh(&script, &patch, LIMIT).map(drop)
    }

    /// The `.git` directory every worktree shares, when this one is linked:
    /// `.git` is then a file that names the worktree's own, where
    /// `commondir` names the shared one.
    pub(crate) fn linked(&self) -> Option<PathBuf> {
        let read = |file: PathBuf| {
            let meta = file.metadata().ok()?;
            (meta.is_file() && meta.len() <= MAX_LINK)
                .then(|| std::fs::read_to_string(file).ok())
                .flatten()
        };
        let link = read(self.root.join(".git"))?;
        let own = crate::wsl::resolve(&self.root, link.strip_prefix("gitdir:")?.trim())?;
        let common = read(own.join("commondir"))?;
        crate::wsl::resolve(&own, common.trim())
    }

    /// The main checkout, from any worktree; `None` for a submodule or a
    /// bare repository's worktree.
    pub(crate) fn main_checkout(&self) -> Option<PathBuf> {
        let git = self.root.join(".git");
        let common = if git.is_dir() { git } else { self.linked()? };
        (common.file_name()? == ".git")
            .then(|| common.parent().map(Path::to_path_buf))
            .flatten()
    }

    pub(crate) fn has_branch(&self, name: &str) -> Result<bool, String> {
        let full = format!("refs/heads/{name}");
        Ok(self.refs()?.iter().any(|(n, _)| *n == full))
    }

    pub(crate) fn delete_branch(&self, name: &str) -> Result<(), String> {
        let script = format!("{PRELUDE}g branch -q -D -- {}", posix(name));
        self.sh(&script, &[], LIMIT).map(drop)
    }

    /// `git worktree add -b <branch> <dir> HEAD`.
    pub(crate) fn add_worktree(&self, branch: &str, dir: &Path) -> Result<(), String> {
        let dir = crate::wsl::to_posix(&dir.to_string_lossy());
        let args = ["worktree", "add", "-b", branch, &dir, "HEAD"].map(str::to_string);
        self.user_git(&args, None, WORKTREE_LIMIT).map(drop)
    }

    /// Every branch as (full name, what a symbolic one points at).
    fn refs(&self) -> Result<Vec<(String, String)>, String> {
        let parts = self.parts(
            "g for-each-ref --format='%(refname)%09%(symref)' refs/heads refs/remotes || exit 1",
            &[],
        )?;
        Ok(parse_refs(&parts[0]))
    }

    pub(crate) fn default_branch(&self) -> Option<String> {
        default_branch(&self.refs().ok()?)
    }

    pub(crate) fn branches(&self) -> Result<Vec<String>, String> {
        Ok(branch_names(&self.refs()?))
    }

    pub(crate) fn push_state(&self) -> Result<crate::git_write::PushState, String> {
        let parts = self.parts(
            r#"H=$(g symbolic-ref -q --short HEAD); printf %s "$H"; b
g rev-parse -q --verify HEAD; b
g config --get "branch.$H.remote"; b
g config --get "branch.$H.merge"; b
g remote || exit 1"#,
            &[],
        )?;
        let part = |i: usize| {
            let text = String::from_utf8_lossy(parts.get(i).map_or(&[][..], |p| p));
            Some(text.trim().to_string()).filter(|t| !t.is_empty())
        };
        let branch = part(0);
        let unborn = part(1).is_none();
        Ok(crate::git_write::PushState {
            upstream: branch.as_ref().and(part(2).zip(part(3))),
            // as for git2: an unborn branch is none yet
            branch: branch.filter(|_| !unborn),
            unborn,
            remotes: part(4)
                .map(|t| t.lines().map(str::to_string).collect())
                .unwrap_or_default(),
        })
    }

    /// `git args` with the user's login environment (their hooks, credential
    /// helpers and ssh), without a terminal to ask on.
    pub(crate) fn user_git(
        &self,
        args: &[String],
        input: Option<&str>,
        limit: Duration,
    ) -> Result<String, String> {
        let mark = boundary();
        let args = args.iter().map(|a| posix(a)).collect::<Vec<_>>().join(" ");
        // a killed `wsl.exe` leaves what it started running, so the limit is
        // kept in there too
        let inner = format!(
            r#"printf '%s\n' {mark}
export GIT_TERMINAL_PROMPT=0 GCM_INTERACTIVE=never
[ -n "$GIT_SSH_COMMAND$GIT_SSH" ] || git config core.sshCommand >/dev/null || export GIT_SSH_COMMAND='ssh -o BatchMode=yes'
if command -v timeout >/dev/null; then exec timeout -k 5 {} git {args}; else exec git {args}; fi"#,
            limit.as_secs().max(1)
        );
        let script = format!("{PRELUDE}exec sh -lc {}", posix(&inner));
        // what a login script printed comes before the mark
        let own = |text: String| match text.split_once(&format!("{mark}\n")) {
            Some((_, own)) => own.to_string(),
            None => text,
        };
        self.sh(
            &script,
            input.unwrap_or_default().as_bytes(),
            limit + Duration::from_secs(10),
        )
        .map(|out| own(String::from_utf8_lossy(&out).into_owned()))
        .map_err(|e| own(e).trim().to_string())
    }
}

/// A word no file or diff can know beforehand.
fn boundary() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let word = || RandomState::new().build_hasher().finish();
    format!("rift{:016x}{:016x}", word(), word())
}

fn split(text: &[u8], mark: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at + mark.len() <= text.len() {
        if text[at] == 0 && text[at..].starts_with(mark) {
            out.push(text[start..at].to_vec());
            at += mark.len();
            start = at;
        } else {
            at += 1;
        }
    }
    out.push(text[start..].to_vec());
    out
}

/// NUL-terminated names.
fn names(list: &[u8]) -> Vec<String> {
    list.split(|b| *b == 0)
        .filter(|n| !n.is_empty())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .collect()
}

fn named(path: &str, status: char) -> FileDiff {
    FileDiff {
        path: path.to_string(),
        old_path: None,
        status,
        added: 0,
        removed: 0,
        binary: false,
        truncated: false,
        hunks: Vec::new(),
        source: None,
    }
}

fn has_source(f: &FileDiff) -> bool {
    f.status == 'M' && !f.binary
}

/// The files of a patch in its order, each with its new side's blob.
fn parse_patch(patch: &[u8]) -> Result<Vec<(FileDiff, git2::Oid)>, String> {
    let patch = readable(patch);
    if patch.is_empty() {
        return Ok(Vec::new());
    }
    let diff = git2::Diff::from_buffer(&patch).map_err(|e| e.message().to_string())?;
    let files = review::collect_as(&diff, false, None, usize::MAX)?;
    let mut out: Vec<(FileDiff, git2::Oid)> = Vec::with_capacity(files.len());
    for (mut file, delta) in files.into_iter().zip(diff.deltas()) {
        let new = delta.new_file();
        // the name as Linux has it: a backslash is part of one there
        if let Some(name) = new.path_bytes().or(delta.old_file().path_bytes()) {
            file.path = String::from_utf8_lossy(name).into_owned();
        }
        // a change of type is two entries, the old one's end and the new
        // one's start; no hunk of it can be applied alone
        if file.status == 'A'
            && let Some((last, id)) = out.last_mut()
            && last.status == 'D'
            && last.path == file.path
        {
            (*last, *id) = (named(&file.path, 'T'), new.id());
            continue;
        }
        out.push((file, new.id()));
    }
    Ok(out)
}

/// `patch` as git2 can read it: with the `---` and `+++` lines git leaves out
/// for an empty file, and without the three-way diffs of a conflict.
fn readable(patch: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(patch.len());
    let mut conflict = false;
    let mut lines = patch
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| {
            if l.starts_with(b"diff ") {
                conflict = !l.starts_with(b"diff --git ");
            }
            !conflict
        })
        .peekable();
    let mut names: &[u8] = &[];
    while let Some(line) = lines.next() {
        out.extend_from_slice(line);
        if let Some(rest) = line.strip_prefix(b"diff --git ") {
            names = rest.trim_ascii_end();
        }
        let ends = lines.peek().is_none_or(|next| next.starts_with(b"diff "));
        let Some(ids) = line.strip_prefix(b"index ").filter(|_| ends) else {
            continue;
        };
        // both sides have the one name, so each is half of the line
        let (mut old, new) = names.split_at(names.len() / 2);
        let mut new = new.trim_ascii_start();
        if ids.starts_with(b"0000000") {
            old = b"/dev/null";
        } else {
            new = b"/dev/null";
        }
        for part in [&b"--- "[..], old, b"\n+++ ", new, b"\n"] {
            out.extend_from_slice(part);
        }
    }
    out
}

/// `patch` (of one file) with its `at`th hunk alone.
fn single_hunk(patch: &[u8], at: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut hunk = None;
    for line in patch.split_inclusive(|b| *b == b'\n') {
        // a hunk's own lines start with a space, `+`, `-` or `\`
        if line.starts_with(b"@@ ") {
            hunk = Some(hunk.map_or(0, |n: usize| n + 1));
        } else if line.starts_with(b"diff ") && !out.is_empty() {
            return None;
        }
        if hunk.is_none_or(|n| n == at) {
            out.extend_from_slice(line);
        }
    }
    hunk.is_some_and(|last| at <= last).then_some(out)
}

fn parse_refs(list: &[u8]) -> Vec<(String, String)> {
    String::from_utf8_lossy(list)
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(name, target)| (name.to_string(), target.to_string()))
        .collect()
}

/// As [`review::default_branch`].
fn default_branch(refs: &[(String, String)]) -> Option<String> {
    let has = |name: &str| refs.iter().any(|(n, _)| n == name);
    let head = refs
        .iter()
        .find(|(n, _)| n == "refs/remotes/origin/HEAD")
        .filter(|(_, target)| has(target))
        .and_then(|(_, target)| target.strip_prefix("refs/remotes/"));
    head.or_else(|| {
        ["main", "master"]
            .into_iter()
            .find(|n| has(&format!("refs/heads/{n}")))
    })
    .or_else(|| {
        ["origin/main", "origin/master"]
            .into_iter()
            .find(|n| has(&format!("refs/remotes/{n}")))
    })
    .map(str::to_string)
}

/// As [`review::branches`].
fn branch_names(refs: &[(String, String)]) -> Vec<String> {
    let of = |prefix: &str| {
        let mut names: Vec<String> = refs
            .iter()
            .filter_map(|(n, _)| n.strip_prefix(prefix))
            .filter(|n| !n.ends_with("/HEAD"))
            .map(str::to_string)
            .collect();
        names.sort();
        names
    };
    let mut out = of("refs/heads/");
    out.extend(of("refs/remotes/"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A repository on this machine, read through its own `sh` and `git`.
    struct Repo(PathBuf);

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn here(root: &Path) -> Option<Command> {
        let mut cmd = Command::new("env");
        cmd.current_dir(root);
        Some(cmd)
    }

    impl Repo {
        /// `None` where there is no `sh` (Windows without Git's tools).
        fn new(name: &str) -> Option<Repo> {
            let ran = Command::new("env")
                .args(["sh", "-c", "git --version"])
                .output();
            if !ran.is_ok_and(|o| o.status.success()) {
                eprintln!("BLOCKED: no sh and git here; WSL's git is untested");
                return None;
            }
            let dir = std::env::temp_dir().join(format!("rift-wslgit-{name}-{}", boundary()));
            fs::create_dir_all(&dir).unwrap();
            let r = Repo(dir);
            r.sh("git init -q -b main . 2>/dev/null || { git init -q .; git symbolic-ref HEAD refs/heads/main; }
                  git config core.autocrlf false; git config user.name t
                  git config user.email t@example.com; git config commit.gpgSign false");
            Some(r)
        }

        fn sh(&self, script: &str) -> String {
            let out = Command::new("env")
                .args(["sh", "-ec", script])
                .current_dir(&self.0)
                .output()
                .unwrap();
            assert!(out.status.success(), "{script}: {out:?}");
            String::from_utf8_lossy(&out.stdout).into_owned()
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn git(&self) -> Git {
            Git {
                root: self.0.clone(),
                start: here,
            }
        }

        fn load(&self) -> Review {
            self.git()
                .load(Base::Uncommitted, true, usize::MAX)
                .unwrap()
        }

        /// The same as git2 reads it.
        fn same(&self, base: Base) -> Review {
            let mut ours = self.git().load(base.clone(), true, usize::MAX).unwrap();
            let mut theirs = review::load_against(&self.0, |_| base).unwrap().unwrap();
            // the two word a missing last newline differently
            for r in [&mut ours, &mut theirs] {
                for f in r.staged.iter_mut().chain(&mut r.unstaged) {
                    f.hunks.iter_mut().for_each(|h| h.id.content_hash = 0);
                }
            }
            let list = ours.branches.take().unwrap();
            assert_eq!(
                list,
                (
                    review::default_branch_of(&self.0),
                    review::branches(&self.0).unwrap()
                )
            );
            assert_eq!(ours.branch, theirs.branch);
            assert_eq!(ours.base, theirs.base);
            assert_eq!(ours.staged, theirs.staged);
            assert_eq!(ours.unstaged, theirs.unstaged);
            ours
        }
    }

    fn lines(edits: &[(usize, &str)]) -> String {
        (1..=30)
            .map(|n| match edits.iter().find(|(at, _)| *at == n) {
                Some((_, text)) => format!("{text}\n"),
                None => format!("line {n}\n"),
            })
            .collect()
    }

    fn file<'a>(files: &'a [FileDiff], path: &str) -> &'a FileDiff {
        files
            .iter()
            .find(|f| f.path == path)
            .unwrap_or_else(|| panic!("{path} in {files:?}"))
    }

    #[test]
    fn a_review_reads_as_git2_reads_it() {
        let Some(r) = Repo::new("same") else { return };
        // nothing committed yet
        r.write("a.txt", &lines(&[]));
        r.write("dir/b c.txt", "one\n");
        r.same(Base::Uncommitted);
        r.write("gone.txt", "x\n");
        r.write("naïve.txt", "no newline");
        r.write("bin", "a\0b");
        r.write("empty gone", "");
        r.sh("git add -A; git commit -qm init");
        r.same(Base::Uncommitted);
        // staged and unstaged edits of one file, and every other kind
        r.write("a.txt", &lines(&[(2, "two")]));
        r.write("staged new.txt", "s\n");
        r.sh("git add -A");
        r.write("a.txt", &lines(&[(2, "two"), (28, "x\r"), (30, "last")]));
        r.write("bin", "a\0c");
        r.write("naïve.txt", "no newline still");
        r.write("new/deep/n.txt", "n\n\nend");
        r.write("empty", "");
        r.write("empty é two", "");
        r.write("z empty last", "");
        fs::remove_file(r.0.join("gone.txt")).unwrap();
        fs::remove_file(r.0.join("empty gone")).unwrap();
        // a user's own settings change nothing
        r.sh(
            "git config diff.noprefix true; git config diff.mnemonicPrefix true
              git config color.ui always; git config diff.interHunkContext 9
              git config diff.renames copies; git config diff.external false",
        );
        let got = r.same(Base::Uncommitted);
        assert_eq!(file(&got.staged, "a.txt").hunks.len(), 1);
        assert_eq!(file(&got.unstaged, "a.txt").hunks.len(), 1);
        assert_eq!(file(&got.unstaged, "new/deep/n.txt").status, '?');
        assert!(file(&got.unstaged, "bin").binary);
        // the repository's index was not written
        assert!(!r.sh("git ls-files").contains("n.txt"));

        r.sh("git switch -qc feat 2>/dev/null || git checkout -qb feat; git commit -qam more");
        r.write("a.txt", &lines(&[(15, "mid")]));
        for base in [Base::DefaultBranch, Base::Branch("main".into())] {
            let got = r.same(base);
            assert_eq!(got.base.unwrap().name, "main");
        }
        let missing = r.git().load(Base::Branch("nope".into()), true, 9);
        assert_eq!(missing, Err("branch nope not found".into()));
        // a list of at most two, no file read for it
        let list = r.git().load(Base::Uncommitted, false, 2).unwrap();
        assert_eq!(list.staged.len() + list.unstaged.len(), 2);
        assert!(list.unstaged.iter().all(|f| f.source.is_none()));
    }

    #[test]
    fn ignored_files_are_left_out_of_a_listing_as_git2_does() {
        let Some(r) = Repo::new("ignored") else {
            return;
        };
        r.write(".gitignore", "*.o\ntarget/\n/only-here\n!keep.o\n");
        r.write("src/.gitignore", "gen\n");
        for path in [
            "a.txt",
            "a.o",
            "keep.o",
            "only-here",
            "target/debug/x",
            "src/main.c",
            "src/main.o",
            "src/gen/x",
            "src/only-here",
            "new/x.o",
            "new/deep/y.c",
            "new/deep/target/z",
            "all/x.o",
            "naïve dir/b.o",
            "naïve dir/c",
        ] {
            r.write(path, "x\n");
        }
        r.sh("git add .gitignore src/main.c src/.gitignore; git commit -qm i");
        let ignored = r.load().ignored.unwrap();
        let repo = git2::Repository::open(&r.0).unwrap();
        for dir in ["", "src", "new", "new/deep", "all", "naïve dir"] {
            let dir = if dir.is_empty() {
                r.0.clone()
            } else {
                r.0.join(dir)
            };
            let ours = crate::fs_tree::listing_known(&dir, &r.0, &ignored, true, 99);
            let theirs = crate::fs_tree::listing_limit(&dir, Some(&repo), true, 99);
            let names = |l: &crate::fs_tree::Listing| {
                l.entries
                    .iter()
                    .map(|e| e.name.clone())
                    // a folder of nothing but ignored files: git names it
                    .filter(|n| n != "all")
                    .collect::<Vec<_>>()
            };
            assert_eq!(names(&ours), names(&theirs), "{dir:?} {ignored:?}");
        }
        assert!(ignored.contains("target/"), "{ignored:?}");
        // the list for a menu does not ask
        let list = r.git().load(Base::Uncommitted, false, 9).unwrap();
        assert_eq!(list.ignored, None);
    }

    #[test]
    fn conflicts_and_nested_repositories_are_names_alone() {
        let Some(r) = Repo::new("conflict") else {
            return;
        };
        r.write("a.txt", "a\n");
        r.sh("git add -A; git commit -qm i; git checkout -qb other");
        r.write("a.txt", "theirs\n");
        r.sh("git commit -qam o; git checkout -q main");
        r.write("a.txt", "ours\n");
        r.sh("git commit -qam m; git merge other >/dev/null 2>&1 || true
              mkdir nested; git init -q nested; echo z > nested/z");
        let got = r.same(Base::Uncommitted);
        let f = file(&got.unstaged, "a.txt");
        assert_eq!((f.status, f.hunks.len()), ('U', 0));
        assert_eq!(file(&got.unstaged, "nested/").status, '?');
        let e = r.git().apply(Op::Revert, "a.txt", None).unwrap_err();
        assert!(e.contains("merge conflict"), "{e}");
        assert!(r.git().apply(Op::Revert, "nested/", None).is_err());
        assert!(r.0.join("nested/z").exists());
        assert!(
            fs::read_to_string(r.0.join("a.txt"))
                .unwrap()
                .contains(">>>>")
        );
    }

    #[test]
    fn whole_files_are_staged_unstaged_and_reverted() {
        let Some(r) = Repo::new("files") else { return };
        let odd = "it's $(x) [1].txt";
        // nothing committed: unstaging keeps the file
        r.write(odd, "one\n");
        r.git().apply(Op::Stage, odd, None).unwrap();
        assert_eq!(file(&r.load().staged, odd).status, 'A');
        r.git().apply(Op::Unstage, odd, None).unwrap();
        assert_eq!(file(&r.load().unstaged, odd).status, '?');
        // `[1]` is no pattern: its match stays as it is
        r.write("it's $(x) 1.txt", "other\n");
        r.sh("git add -A; git commit -qm i");
        r.write(odd, "two\n");
        r.write("it's $(x) 1.txt", "edited\n");
        r.git().apply(Op::Stage, odd, None).unwrap();
        let got = r.load();
        assert_eq!((got.staged.len(), got.unstaged.len()), (1, 1));
        r.git().apply(Op::Unstage, odd, None).unwrap();
        assert!(r.load().staged.is_empty());
        r.git().apply(Op::Revert, odd, None).unwrap();
        let read = |p: &str| fs::read_to_string(r.0.join(p)).unwrap();
        assert_eq!(read(odd), "one\n");
        assert_eq!(read("it's $(x) 1.txt"), "edited\n");
        // a deletion staged, and undone in the working tree
        fs::remove_file(r.0.join(odd)).unwrap();
        r.git().apply(Op::Stage, odd, None).unwrap();
        assert_eq!(file(&r.load().staged, odd).status, 'D');
        r.git().apply(Op::Unstage, odd, None).unwrap();
        r.git().apply(Op::Revert, odd, None).unwrap();
        assert_eq!(read(odd), "one\n");
        // untracked: the file goes; never what a folder in its place holds
        r.write("-new", "n\n");
        r.git().apply(Op::Revert, "-new", None).unwrap();
        assert!(!r.0.join("-new").exists());
        fs::remove_file(r.0.join(odd)).unwrap();
        r.write(&format!("{odd}/kept"), "work\n");
        assert!(r.git().apply(Op::Revert, odd, None).is_err());
        assert_eq!(read(&format!("{odd}/kept")), "work\n");
    }

    #[test]
    fn single_hunks_are_staged_unstaged_and_reverted() {
        let Some(r) = Repo::new("hunks") else { return };
        r.write("d/a.txt", &lines(&[]));
        r.sh("git add -A; git commit -qm i");
        let edits = [(2, "two"), (3, "+ three"), (15, "@@ -1 +1 @@"), (30, "end")];
        r.write("d/a.txt", &lines(&edits));
        let p = "d/a.txt";
        let hunk = |staged: bool, n: usize| {
            let got = r.load();
            let files = if staged { &got.staged } else { &got.unstaged };
            file(files, p).hunks[n].id
        };
        assert_eq!(file(&r.load().unstaged, p).hunks.len(), 3);
        r.git().apply(Op::Stage, p, Some(hunk(false, 1))).unwrap();
        assert_eq!(
            r.sh("git show :d/a.txt"),
            lines(&[(15, "@@ -1 +1 @@")]),
            "the middle one alone"
        );
        r.git().apply(Op::Unstage, p, Some(hunk(true, 0))).unwrap();
        assert!(r.load().staged.is_empty());
        r.git().apply(Op::Revert, p, Some(hunk(false, 0))).unwrap();
        let read = || fs::read_to_string(r.0.join(p)).unwrap();
        assert_eq!(read(), lines(&[(15, "@@ -1 +1 @@"), (30, "end")]));
        // the file moved on since the panel read it: nothing is written
        let old = hunk(false, 0);
        r.write(p, &lines(&[(15, "again"), (30, "end")]));
        for op in [Op::Stage, Op::Revert] {
            let e = r.git().apply(op, p, Some(old)).unwrap_err();
            assert!(e.contains("moved"), "{e}");
        }
        assert_eq!(read(), lines(&[(15, "again"), (30, "end")]));
        // an untracked file is one hunk
        r.write("n.txt", "no newline");
        let id = file(&r.load().unstaged, "n.txt").hunks[0].id;
        r.git().apply(Op::Stage, "n.txt", Some(id)).unwrap();
        assert_eq!(r.sh("git show :n.txt"), "no newline");
        r.git().apply(Op::Unstage, "n.txt", None).unwrap();
        r.git().apply(Op::Revert, "n.txt", Some(id)).unwrap();
        assert!(!r.0.join("n.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn linux_names_types_and_modes() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let Some(r) = Repo::new("linux") else { return };
        r.write("a\\b", "x\n");
        r.write("new\nline", "x\n");
        r.write("run.sh", "x\n");
        symlink("run.sh", r.0.join("link")).unwrap();
        r.sh("git add -A; git commit -qm i");
        r.write("a\\b", "y\n");
        r.write("new\nline", "y\n");
        fs::set_permissions(r.0.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_file(r.0.join("link")).unwrap();
        r.write("link", "a file\n");
        let got = r.load();
        for (path, status) in [
            ("a\\b", 'M'),
            ("new\nline", 'M'),
            ("run.sh", 'M'),
            ("link", 'T'),
        ] {
            assert_eq!(file(&got.unstaged, path).status, status, "{path:?}");
            r.git().apply(Op::Stage, path, None).unwrap();
        }
        assert!(r.load().unstaged.is_empty());
        assert!(r.sh("git ls-files -s run.sh").starts_with("100755"));
    }

    /// The public calls on a repository in a real distribution, given as
    /// `RIFT_WSL_HOME=\\\\wsl.localhost\\Ubuntu\\home\\me`:
    /// `cargo test -p rift-core --lib in_a_distribution -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs a WSL distribution"]
    fn in_a_distribution() {
        let home = PathBuf::from(std::env::var_os("RIFT_WSL_HOME").expect("RIFT_WSL_HOME"));
        let name = format!("rift-test {}", boundary());
        let sh = |dir: &Path, script: &str| {
            let out = crate::wsl::command_in(dir)
                .unwrap()
                .args(["sh", "-c", "set -f;IFS=;eval $(cat)"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .and_then(|mut c| {
                    use std::io::Write;
                    let script = format!("unset IFS\nset -e +f\n{script}");
                    c.stdin.take().unwrap().write_all(script.as_bytes())?;
                    c.wait_with_output()
                })
                .unwrap();
            assert!(out.status.success(), "{script}: {out:?}");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        sh(
            &home,
            &format!(
                r#"mkdir '{name}'; cd '{name}'; git init -q .; git symbolic-ref HEAD refs/heads/main
git config user.name t; git config user.email t@example.com; git config commit.gpgSign false
echo x > 'a\b'; echo x > 'new
line'; echo x > run.sh; echo x > "it's \$HOME é"; ln -s run.sh link; seq 40 > n; git add -A; git commit -qm i
echo y > 'a\b'; echo y > 'new
line'; echo y > "it's \$HOME é"; chmod +x run.sh; rm link; echo f > link
sed -i 's/^5$/five/;s/^30$/thirty/' n; echo u > untracked"#
            ),
        );
        let root = home.join(&name);
        let load = || review::load(&root).unwrap().unwrap();
        let got = load();
        assert_eq!((got.root.as_path(), got.branch.as_str()), (&*root, "main"));
        assert_eq!(got.unstaged.len(), 7, "{got:?}");
        for (path, status) in [
            ("a\\b", 'M'),
            ("new\nline", 'M'),
            ("run.sh", 'M'),
            ("it's $HOME é", 'M'),
            ("link", 'T'),
            ("untracked", '?'),
        ] {
            assert_eq!(file(&got.unstaged, path).status, status, "{path:?}");
            review::apply(&root, Op::Stage, path, None).unwrap();
        }
        let id = file(&got.unstaged, "n").hunks[1].id;
        review::apply(&root, Op::Stage, "n", Some(id)).unwrap();
        let got = load();
        assert_eq!((got.staged.len(), got.unstaged.len()), (7, 1));
        assert_eq!(sh(&root, "git show :n | sed -n '5p;30p'"), "5\nthirty\n");
        assert!(sh(&root, "git ls-files -s run.sh link").starts_with("100644"));
        assert!(sh(&root, "git ls-files -s run.sh").starts_with("100755"));
        review::apply(&root, Op::Unstage, "run.sh", None).unwrap();
        review::apply(&root, Op::Revert, "run.sh", None).unwrap();
        review::apply(&root, Op::Revert, "n", None).unwrap();
        assert!(load().unstaged.is_empty());
        crate::git_write::commit(&root, "it's a \"message\"").unwrap();
        assert_eq!(sh(&root, "git log -1 --format=%s"), "it's a \"message\"\n");
        assert!(load().staged.is_empty());

        // worktrees beside it, from the main checkout and from one of them
        use crate::git;
        assert_eq!(git::main_checkout(&root).as_deref(), Some(&*root));
        assert_eq!(git::suggest_worktree_branch(&root).as_deref(), Some("wt-1"));
        let first = git::add_worktree(&root, "wt-1").unwrap();
        assert_eq!(first, home.join(format!("{name}.worktrees")).join("wt-1"));
        assert!(sh(&first, "git ls-files -s run.sh; test -x link || echo ok").ends_with("ok\n"));
        let info = |dir: &Path| {
            let (tx, rx) = std::sync::mpsc::channel();
            let tx = std::sync::Mutex::new(tx);
            let worker = git::GitWorker::new(std::sync::Arc::new(move |_, info| {
                let _ = tx.lock().unwrap().send(info);
            }));
            worker.request(1, dir.to_path_buf());
            rx.recv_timeout(LIMIT).unwrap().unwrap()
        };
        assert_eq!(info(&root).worktree, None);
        let got = info(&first);
        assert_eq!(got.branch, "wt-1");
        let linked = got.worktree.unwrap();
        assert_eq!((linked.name.as_str(), &linked.path), ("wt-1", &first));
        assert_eq!(linked.common_dir, root.join(".git"));
        assert_eq!(git::main_checkout(&first).as_deref(), Some(&*root));
        assert_eq!(
            git::suggest_worktree_branch(&first).as_deref(),
            Some("wt-2")
        );
        assert_eq!(load().root, root);
        // refused: the branch exists, the name is none, the folder is taken
        let e = git::add_worktree(&first, "wt-1").unwrap_err();
        assert!(e.contains("already exists"), "{e}");
        assert!(git::add_worktree(&root, "a b").is_err());
        sh(
            &home,
            &format!("mkdir '{name}.worktrees/full'; echo x > '{name}.worktrees/full/x'"),
        );
        let e = git::add_worktree(&root, "full").unwrap_err();
        assert!(
            e.contains("already exists") && !e.contains("left behind"),
            "{e}"
        );
        assert!(!git::local_branches(&root).contains(&"full".to_string()));
        assert!(git::add_worktree(&first, "it's/deep").unwrap().is_dir());

        sh(&home, &format!("rm -rf '{name}' '{name}.worktrees'"));
    }

    #[test]
    fn commits_and_pushes_with_the_repositorys_git() {
        let Some(r) = Repo::new("commit") else { return };
        let limit = Duration::from_secs(60);
        let commit = ["commit", "--file=-"].map(str::to_string);
        assert!(r.git().push_state().unwrap().unborn);
        r.write("a", "a\n");
        r.sh("git add a");
        let out = r
            .git()
            .user_git(&commit, Some("it's \"it\"\n\nbody é\n"), limit)
            .unwrap();
        assert!(out.starts_with('['), "{out}");
        assert_eq!(
            r.sh("git log -1 --format=%B").trim_end(),
            "it's \"it\"\n\nbody é"
        );
        let e = r.git().user_git(&commit, Some("m"), limit).unwrap_err();
        assert!(e.contains("nothing to commit"), "{e}");
        r.sh("git init -q --bare .git/up; git remote add origin ./.git/up");
        let state = r.git().push_state().unwrap();
        assert_eq!(state, crate::git_write::push_state(&r.0).unwrap());
        let args = crate::git_write::push_args(&state).unwrap();
        r.git().user_git(&args, None, limit).unwrap();
        let state = r.git().push_state().unwrap();
        assert_eq!(
            state.upstream,
            Some(("origin".into(), "refs/heads/main".into()))
        );
        assert_eq!(state, crate::git_write::push_state(&r.0).unwrap());
    }

    #[test]
    fn an_answer_cut_short_is_no_review() {
        assert_eq!(
            split(b"a\0m\0b\0m\0", b"\0m\0"),
            [b"a".to_vec(), b"b".to_vec(), Vec::new()]
        );
        assert_eq!(split(b"a\0m\0b", b"\0m\0"), [b"a".to_vec(), b"b".to_vec()]);
        let patch =
            b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n@@ -9 +9 @@\n-c\n+d\n";
        let second = single_hunk(patch, 1).unwrap();
        assert!(second.ends_with(b"+++ b/x\n@@ -9 +9 @@\n-c\n+d\n"));
        assert_eq!(single_hunk(patch, 2), None);
    }
}
