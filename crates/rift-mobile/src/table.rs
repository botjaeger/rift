//! Whether a command's output is a table: its columns line up down the rows
//! (`docker ps`, `ls -l`, `kubectl get`, `ps aux`, `df -h`, `git diff
//! --stat`, a database's grid), so a row wider than the phone reads better
//! whole than wrapped. Everything else (logs, prose, source code, one very
//! long line) wraps.
//!
//! Only the first [`LOOK`] lines with text are looked at, the first few as
//! soon as they are there, so the answer comes early and never goes back
//! from "table". Output is untrusted: a line counts to [`LINE`] cells.

/// Lines looked at, at most.
pub const LOOK: usize = 20;
/// Cells of a line looked at, at most.
pub const LINE: usize = 400;
/// Rows looked at for them, at most: an output can have thousands without
/// text, and it is looked at on every read until it is told.
pub const ROWS: usize = 400;
/// The answers are worked out over this many first lines (and over all of a
/// finished output's), however the stream was cut into reads.
const AT: [usize; 6] = [2, 3, 5, 8, 13, LOOK];

/// One line: a character a cell, a wide one in both its cells.
pub type Line = Vec<char>;

/// Whether `lines` (the output's first ones with text, whole) are a table;
/// None while more of them (`done` false) can still show it.
pub fn judge(lines: &[Line], done: bool) -> Option<bool> {
    let looks = AT.into_iter().filter(|&n| n <= lines.len());
    if looks
        .chain(done.then_some(lines.len()))
        .any(|n| is_table(&lines[..n]))
    {
        return Some(true);
    }
    (done || lines.len() >= LOOK).then_some(false)
}

/// A line of rule characters only: a table's frame, no row of it.
pub fn is_frame(line: &[char]) -> bool {
    let frame = |c: &char| matches!(c, '-' | '=' | '_' | '+' | '|' | ' ' | '─'..='╿');
    line.iter().all(frame)
}

fn is_table(lines: &[Line]) -> bool {
    let n = lines.len();
    if n < 2 {
        return false;
    }
    let most = |f: &dyn Fn(&str) -> bool| {
        let yes = lines.iter().filter(|l| f(&l.iter().collect::<String>()));
        yes.count() * 2 >= n
    };
    if most(&is_log) {
        return false;
    }
    // a title or a total among the rows
    let odd = if n < 5 { 0 } else { (n / 5).min(2) };
    if most(&is_listing) || has_bars(lines, odd) {
        return true;
    }
    // a head in capitals names the columns: then two are enough
    let words = |c: &&char| c.is_alphabetic();
    let head = lines[0].iter().filter(words).count() > 1
        && lines[0].iter().filter(words).all(|c| !c.is_lowercase());
    columns(lines, odd) >= if head { 1 } else { 2 }
}

/// A line that starts with a time or a level, after at most one other word
/// (`web-1 | 2026-…`, an address).
fn is_log(line: &str) -> bool {
    let words: Vec<&str> = line
        .split_whitespace()
        .filter(|w| w.contains(char::is_alphanumeric))
        .take(3)
        .collect();
    let Some(first) = words.first() else {
        return false;
    };
    let level = first.trim_matches(|c: char| !c.is_alphanumeric());
    const LEVELS: [&str; 8] = [
        "trace", "debug", "info", "notice", "warn", "warning", "error", "fatal",
    ];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    LEVELS.iter().any(|l| level.eq_ignore_ascii_case(l))
        || words.iter().take(2).any(|w| has_time(w))
        || MONTHS.contains(first) && words.get(2).is_some_and(|w| has_time(w))
}

/// `10:00:00`, `2026-12-24` or `2026/12/24` in a word.
fn has_time(word: &str) -> bool {
    let shape: String = word
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    ["00:00:00", "0000-00-00", "0000/00/00"]
        .iter()
        .any(|t| shape.contains(t))
}

/// A row of `ls -l`: it starts with the file's type and rights.
fn is_listing(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() > 10
        && b"-dlbcpsD".contains(&b[0])
        && b[1..10].iter().all(|c| b"-rwxsStT".contains(c))
        && line.split_whitespace().count() >= 7
}

/// Columns parted by bars that stand under each other: two bars with text
/// before them, or one with a count after it (`git diff --stat`).
fn has_bars(lines: &[Line], odd: usize) -> bool {
    let bar = |c: Option<&char>| matches!(c, Some('|' | '│' | '┃' | '║'));
    let width = lines.iter().map(Vec::len).max().unwrap_or(0);
    let need = lines.len() - odd;
    let mut found = 0;
    for col in 0..width {
        let with = || {
            lines
                .iter()
                .filter(|l| bar(l.get(col)) && l[..col].iter().any(|c| c.is_alphanumeric()))
        };
        if with().count() < need.max(2) {
            continue;
        }
        found += 1;
        let counts = |l: &Line| {
            let rest: String = l[col + 1..].iter().collect();
            let word = rest.split_whitespace().next().unwrap_or("");
            word == "Bin" || !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit())
        };
        if found == 2 || with().all(counts) {
            return true;
        }
    }
    false
}

/// How many times the lines leave the same cells blank between two texts,
/// the space there made up to line the next one up: not one blank by chance
/// (prose), nor after a word that is the same on every line.
fn columns(lines: &[Line], odd: usize) -> usize {
    let width = lines.iter().map(Vec::len).max().unwrap_or(0);
    let text = |l: &Line, col: usize| l.get(col).is_some_and(|c| *c != ' ');
    let free: Vec<bool> = (0..width)
        .map(|col| lines.iter().filter(|l| text(l, col)).count() <= odd)
        .collect();
    // the runs of cells with text, a column each
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for col in (0..width).filter(|&c| !free[c]) {
        match runs.last_mut() {
            Some((_, end)) if *end == col => *end += 1,
            _ => runs.push((col, col + 1)),
        }
    }
    let mut found = 0;
    for pair in runs.windows(2) {
        let ((from, end), (next, _)) = (pair[0], pair[1]);
        let mut before = Vec::new();
        let mut padded = false;
        for l in lines {
            let last = (from..end.min(l.len())).rev().find(|&c| text(l, c));
            let then = (next..l.len()).find(|&c| text(l, c));
            let (Some(last), Some(then)) = (last, then) else {
                continue;
            };
            padded |= then - last > 2;
            before.push(l[from..=last].iter().collect::<String>());
        }
        let words = before.iter().filter(|w| w.contains(char::is_alphanumeric));
        let named = words.count() * 2 > before.len();
        let vary = before.iter().any(|w| w.trim() != before[0].trim());
        if padded && named && vary && before.len() * 2 >= lines.len() {
            found += 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use crate::term::Pane;

    /// What the block of a command with this output is judged, fed in reads
    /// of `read` bytes; the answers on the way never go back from a table.
    fn fed(out: &str, cols: usize, read: usize) -> Option<bool> {
        let mut p = Pane::new(cols, 30);
        p.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07x\r\n\x1b]133;C;cmdline_url=x\x07");
        let bytes = out.replace('\n', "\r\n").into_bytes();
        let mut told: Option<bool> = None;
        for part in bytes.chunks(read) {
            p.feed(part);
            let now = p.marks.list[0].table;
            assert!(told.is_none() || now == told, "{told:?} then {now:?}");
            told = now;
        }
        p.feed(b"\x1b]133;D;0\x07");
        let end = p.marks.list[0].table;
        assert!(told.is_none() || end == told);
        end
    }

    fn table(out: &str) -> bool {
        let whole = fed(out, 200, usize::MAX >> 1).expect("a finished output is judged");
        // however the stream is cut, and whatever the computer's width is
        for (cols, read) in [(200, 7), (200, 1), (70, 64)] {
            assert_eq!(fed(out, cols, read), Some(whole), "{cols} {read}:\n{out}");
        }
        whole
    }

    const DOCKER: &str = "\
CONTAINER ID   IMAGE                      COMMAND                  CREATED        STATUS                  PORTS                                         NAMES
9f3a1c27b0de   postgres:17-alpine         \"docker-entrypoint.s…\"   3 weeks ago    Up 2 days (healthy)     0.0.0.0:5432->5432/tcp, [::]:5432->5432/tcp   project1-db-1
41be0a9d55c2   redis:7-alpine             \"docker-entrypoint.s…\"   3 weeks ago    Up 2 days                                                             project1-cache-1
c07d9e8812fa   ghcr.io/acme/worker:2.14   \"/app/worker --queue…\"   2 hours ago    Exited (1) 5 min ago                                                  project1-worker-1
";

    #[test]
    fn docker_ps_is_a_table_also_with_empty_cells_and_with_one_row() {
        assert!(table(DOCKER));
        let one: String = DOCKER.split_inclusive('\n').take(2).collect();
        assert!(table(&one));
        // the head alone is a line
        let head: String = DOCKER.split_inclusive('\n').take(1).collect();
        assert!(!table(&head));
        assert!(table(
            "DRIVER    VOLUME NAME\nlocal     0b4d1f6a7c3e9d2b5a8f0c1e2d3b4a5968778695a4b3c2d1e0f9a8b7c6d5e4f3\nlocal     project1_db\n"
        ));
    }

    #[test]
    fn file_lists_are_tables() {
        assert!(table(
            "total 48
drwxr-xr-x@ 14 user1  staff    448 Dec 24 09:12 .
drwxr-xr-x  31 user1  staff    992 Dec 20 18:40 ..
-rw-r--r--   1 user1  staff  18231 Dec 24 09:10 a-rather-long-file-name-for-a-report-of-the-year.md
-rw-r--r--   1 user1  staff    214 Nov  2 11:03 package.json
"
        ));
        // GNU's, nothing to pad: the rights at the start say it
        assert!(table(
            "total 8
-rw-r--r-- 1 user1 user1 1234 Dec 24 09:12 one-file-with-a-long-name-in-it.txt
-rw-r--r-- 1 user1 user1 4321 Dec 24 09:12 two-file-with-a-long-name-in-it.txt
"
        ));
        // plain `ls`, its names in columns
        assert!(table(
            "AGENTS.md               Cargo.toml              crates                  packaging
CHANGELOG.md            DESIGN.md               docs                    scripts
CLAUDE.md               LICENSE                 docs.md                 site
"
        ));
    }

    #[test]
    fn process_disk_and_cluster_lists_are_tables() {
        assert!(table(
            "USER               PID  %CPU %MEM      VSZ    RSS   TT  STAT STARTED      TIME COMMAND
_windowserver      397  12.4  0.6 412345678 104832   ??  Ss   10Dec26 512:03.11 /System/Library/PrivateFrameworks/SkyLight.framework/Resources/WindowServer -daemon
user1            81234   3.1  1.2 419238272 201344   ??  S     9:02AM   1:20.44 /Applications/Rift.app/Contents/MacOS/rift-terminal
root                 1   0.0  0.1 410236912  21456   ??  Ss   10Dec26  20:14.70 /sbin/launchd
"
        ));
        assert!(table(
            "Filesystem        Size    Used   Avail Capacity iused ifree %iused  Mounted on
/dev/disk3s1s1   926Gi    11Gi   512Gi     3%    447k  4.3G    0%   /
devfs            205Ki   205Ki     0Bi   100%     708     0  100%   /dev
/dev/disk3s6     926Gi   2.0Gi   512Gi     1%       2  5.4G    0%   /System/Volumes/VM
"
        ));
        assert!(table(
            "NAME                       READY   STATUS             RESTARTS        AGE
api-6d5f9c7b8d-2xkqp       1/1     Running            0               3d4h
worker-7c9d8f6b5-zz4mt     0/1     CrashLoopBackOff   12 (2m1s ago)   58m
"
        ));
        // a title over the head
        assert!(table(
            "Active Internet connections (servers and established)
Proto Recv-Q Send-Q Local Address           Foreign Address         State       PID/Program name
tcp        0      0 0.0.0.0:22              0.0.0.0:*               LISTEN      812/sshd: /usr/sbin
tcp        0      0 127.0.0.1:5432          0.0.0.0:*               LISTEN      1021/postgres
tcp        0    312 10.0.0.12:22            10.0.0.7:52144          ESTABLISHED 90211/sshd: user1
udp        0      0 0.0.0.0:68              0.0.0.0:*                           640/systemd-networkd
"
        ));
    }

    #[test]
    fn counts_and_grids_with_bars_are_tables() {
        assert!(table(
            " crates/rift-mobile/src/chrome.rs            | 212 +++++++++++++++++++-----
 crates/rift-mobile/src/wrap.rs              |  64 ++++--
 mobile-next/assets/icon.png                 | Bin 1204 -> 2210 bytes
 docs/a.md                                   |   2 +-
 4 files changed, 241 insertions(+), 38 deletions(-)
"
        ));
        assert!(table(
            " id |      email       |  plan
----+------------------+--------
  1 | a@example.com    | free
  2 | bbb@example.com  | business
(2 rows)
"
        ));
        assert!(table(
            "+----+--------+
| id | name   |
+----+--------+
|  1 | alpha  |
|  2 | beta   |
+----+--------+
"
        ));
    }

    #[test]
    fn a_log_wraps_however_well_its_starts_line_up() {
        let spring = |i: usize| {
            format!(
                "2026-12-24 10:00:{:02}.123  {} 8123 --- [{:>15}] o.s.b.w.{:<24} : Request number {i} took {} ms\n",
                i % 60,
                ["INFO ", "WARN "][i % 2],
                ["main", "nio-8080-exec-1"][i % 2],
                ["Tomcat", "Dispatcher", "Pool"][i % 3],
                i * 7
            )
        };
        for n in [1, 2, 3, 20, 100] {
            assert!(!table(&(0..n).map(spring).collect::<String>()), "{n}");
        }
        for line in [
            "Dec 24 10:00:0{} host1 sshd[812]:   Accepted  publickey for user1 from 10.0.0.{}\n",
            "web-1     | 2026-12-24T10:00:0{}Z  GET    /api/items/{}   200   12ms\n",
            "10.0.0.7 - - [24/Dec/2026:10:00:0{} +0000] \"GET  /items/{}   HTTP/1.1\" 200 612\n",
            "[INFO ] module{}      request   {}  done in 12 ms\n",
            "npm warn deprecated  package{}   this version is no longer supported {}\n",
        ] {
            let of = |i: usize| line.replace("{}", &i.to_string());
            assert!(!table(&(1..9).map(of).collect::<String>()), "{line}");
        }
    }

    #[test]
    fn prose_and_one_long_line_wrap() {
        assert!(!table(&format!(
            "ssh-ed25519 {} user1@host1\n",
            "AAAAC3NzaC1lZDI1NTE5".repeat(12)
        )));
        assert!(!table(
            "The quick brown fox jumps over the lazy dog, and then it goes on to the next field.
A line of prose has its blanks where its words end, not where the line over it has them.
"
        ));
        // help: two columns, the second one prose
        assert!(!table(
            "Usage: ls [OPTION]... [FILE]...
List information about the FILEs (the current directory by default).
  -a, --all                  do not ignore entries starting with .
  -A, --almost-all           do not list implied . and ..
      --author               with -l, print the author of each file
  -b, --escape               print C-style escapes for nongraphic characters
"
        ));
        // a build: the same words at the start of every line
        assert!(!table(
            "[  1%] Building CXX object src/CMakeFiles/app.dir/main.cpp.o
[  9%] Building CXX object src/CMakeFiles/app.dir/a-longer-name.cpp.o
[ 14%] Building CXX object src/CMakeFiles/app.dir/x.cpp.o
[100%] Linking CXX executable app
"
        ));
        assert!(!table(""));
    }

    /// Source code wraps: its indentation is not a column, and a long line
    /// of it is read from its start to its end like prose.
    #[test]
    fn source_code_wraps() {
        assert!(!table(
            "pub fn place(pane: &Pane, cells: &Cells, view: [f32; 2]) -> Option<Chrome> {
    if pane.alt_screen() {
        return None;
    }
    let total = crate::render::used_rows(pane);
    let oldest = pane.oldest_abs(); // the row the history starts at
    let doc = |abs: u64| abs.checked_sub(oldest).map(|r| (r as usize).min(total));
    for (i, b) in list.iter().enumerate() {
        let Some(p) = doc(b.prompt) else { continue };
    }
}
"
        ));
    }

    #[test]
    fn wide_characters_count_two_cells() {
        // each row is padded to the same cells, not to the same characters
        assert!(table(
            "名前          状態      説明
漢字の箱      動作中    長い説明がここに入ります
box-1         停止      short
🦀 crab       動作中    emoji take two cells as well
"
        ));
    }

    #[test]
    fn a_long_table_is_told_by_its_first_rows() {
        for n in [1, 20, 100] {
            let rows: String = (0..n)
                .map(|i| format!("pod-{:<20} {}/1     Running   {}d\n", i * 37, i % 2, i * 11))
                .collect();
            assert!(
                table(&format!(
                    "NAME                     READY   STATUS    AGE\n{rows}"
                )),
                "{n}"
            );
        }
        // and stays one, whatever follows
        let prose = "and then the text of a file that is no table at all, line after line\n";
        assert!(table(&format!("{DOCKER}{}", prose.repeat(40))));
        // a title over the head is no row of it
        assert!(table(
            "Active Internet connections (including servers)
Proto Recv-Q Send-Q  Local Address          Foreign Address        (state)
tcp4       0      0  192.168.1.20.52114     17.57.146.20.5223      ESTABLISHED
tcp4       0      0  127.0.0.1.5432         *.*                    LISTEN
tcp46      0      0  *.3000                 *.*                    LISTEN
udp4       0      0  *.5353                 *.*
"
        ));
    }
}
